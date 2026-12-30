//! Interface em egui. Os dados vêm do banco local e só são relidos quando algo muda.
mod board; mod campaigns; mod chats; mod dialogs; pub mod icons; pub mod kit; mod leads; mod results; #[cfg(debug_assertions)] mod robot; mod settings; mod work;
use crate::{crm::*, db::*, engine::{self, Shared}, update, wa};
use eframe::egui::{self, Align, CornerRadius, CursorIcon, Frame, Key, Layout, Margin, Modifiers, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use kit::*;
use std::{collections::HashMap, sync::atomic::Ordering, time::Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { Chats, Work, Board, Agenda, Campaigns, Leads, Results, Settings }
const NAV: [(Page, &str, &str, &str); 8] = [
    (Page::Chats, "Conversas", icons::MESSAGE_CIRCLE, ""), (Page::Work, "Retornos", icons::ROTATE_CCW, ""), (Page::Board, "Funil", icons::LAYERS, ""), (Page::Agenda, "Agenda", icons::CALENDAR_DAYS, ""),
    (Page::Campaigns, "Campanhas", icons::RADAR, "Prospecção"), (Page::Leads, "Leads", icons::BUILDING_2, ""), (Page::Results, "Resultados", icons::CHART_NO_AXES_COLUMN, "Gestão"), (Page::Settings, "Ajustes", icons::SETTINGS_2, ""),
];

#[derive(Default)]
pub struct Data {
    pub leads: Vec<Lead>, pub index: HashMap<i64, usize>, pub last: HashMap<i64, Msg>, pub msgs: Vec<Msg>, pub events: Vec<Event>, pub drafts: Vec<Msg>, pub queue: i64,
    pub followups: Vec<Followup>, pub meetings: Vec<Meeting>, pub campaigns: Vec<Campaign>, pub settings: Settings, pub cold: i64, pub block: Option<String>, pub results: results::Numbers,
}
impl Data {
    pub fn lead(&self, id: i64) -> Option<&Lead> { self.index.get(&id).map(|i| &self.leads[*i]) }
    fn load(core: &engine::Core, sel: Option<i64>, page: Page) -> Res<Self> {
        let on = core.wa.lock().unwrap().state == wa::State::On;
        let c = core.db();
        let leads: Vec<Lead> = all(&c, "SELECT * FROM leads WHERE list_status<>'ignorado' ORDER BY coalesce(last_at,0) DESC, score DESC, id DESC", [])?;
        let last: Vec<Msg> = all(&c, "SELECT * FROM messages WHERE id IN (SELECT max(id) FROM messages WHERE status<>'rascunho' GROUP BY lead_id)", [])?;
        let (msgs, events) = match sel { Some(id) => {
            let mut m = history(&c, id, 200)?;
            m.extend(all::<Msg>(&c, "SELECT * FROM messages WHERE lead_id=? AND status='rascunho' ORDER BY id DESC LIMIT 1", [id])?);
            (m, all(&c, "SELECT * FROM events WHERE lead_id=? ORDER BY id DESC LIMIT 30", [id])?)
        } None => Default::default() };
        Ok(Self {
            index: leads.iter().enumerate().map(|(i, l)| (l.id, i)).collect(), last: last.into_iter().map(|m| (m.lead_id, m)).collect(), msgs, events,
            drafts: all(&c, "SELECT * FROM messages WHERE status='rascunho' ORDER BY (kind='resposta') DESC, id LIMIT 300", [])?, queue: count(&c, "SELECT count(*) FROM messages WHERE status='fila'", [])?,
            followups: all(&c, "SELECT * FROM followups WHERE status='pendente' ORDER BY due_at LIMIT 500", [])?, meetings: all(&c, "SELECT * FROM meetings ORDER BY starts_at DESC LIMIT 500", [])?,
            campaigns: all(&c, "SELECT * FROM campaigns ORDER BY id DESC", [])?, settings: settings(&c), cold: engine::cold_today(&c), block: engine::cold_block(&c, on, chrono::Local::now()),
            results: if page == Page::Results { results::load(&c)? } else { Default::default() }, leads,
        })
    }
}

pub struct App {
    core: Shared, pub t: Theme, page: Page, data: Data, seen: (u64, Page, Option<i64>), loaded: Instant, toasts: Vec<(String, bool, Instant)>,
    sel: Option<i64>, chats: chats::State, dialog: Option<dialogs::Dialog>, campaign: Option<i64>, leads: leads::State, settings: settings::State, drafts: HashMap<i64, String>, week: i64, panel: bool,
    #[cfg(debug_assertions)] robot: Option<robot::Robot>,
}
impl App {
    pub fn new(cc: &eframe::CreationContext, core: Shared) -> Self {
        fonts(&cc.egui_ctx);
        let set = settings(&core.db());
        let t = Theme::new(set.dark);
        t.apply(&cc.egui_ctx);
        let _ = core.ctx.set(cc.egui_ctx.clone());
        Self { t, page: Page::Chats, data: Data::default(), seen: (0, Page::Chats, None), loaded: Instant::now(), toasts: vec![], sel: None, chats: Default::default(), dialog: None, campaign: None,
            leads: Default::default(), settings: settings::State::new(&if set.ready { set } else { set.first_run() }), drafts: HashMap::new(), week: 0, panel: true, core,
            #[cfg(debug_assertions)] robot: robot::Robot::from_args() }
    }
    /// Executa uma mudança no banco, avisa se der errado e atualiza a tela.
    pub fn act<T>(&mut self, f: impl FnOnce(&rusqlite::Connection) -> Res<T>) -> Option<T> {
        let r = f(&self.core.db());
        self.core.changed();
        r.map_err(|e| self.core.toast(e.to_string(), true)).ok()
    }
    pub fn open(&mut self, id: i64) { self.page = Page::Chats; self.sel = Some(id); self.chats.opened(); }
    fn refresh(&mut self) {
        let v = self.core.version.load(Ordering::Relaxed);
        let key = (v, self.page, self.sel);
        if self.seen == key && self.loaded.elapsed().as_secs() < 60 { return; }
        match Data::load(&self.core, self.sel, self.page) { Ok(d) => self.data = d, Err(e) => self.toasts.push((e.to_string(), true, Instant::now())) }
        self.seen = key;
        self.loaded = Instant::now();
        if self.sel.is_some_and(|s| self.data.lead(s).is_none()) { self.sel = None; }
        self.toasts.extend(self.core.toasts.lock().unwrap().drain(..).map(|(a, b)| (a, b, Instant::now())));
    }

    fn side(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.horizontal(|ui| { logo(ui, 34.0); ui.label(RichText::new("Zap Connection").font(bold(16.5))); });
        ui.add_space(8.0);
        let waiting = self.data.leads.iter().filter(|l| l.waiting_since.is_some()).count() as i64;
        let due = self.data.drafts.len() as i64 + self.data.followups.iter().filter(|f| !f.auto && f.due_at <= now()).count() as i64;
        for (p, name, ic, group) in NAV {
            if !group.is_empty() { ui.add_space(10.0); ui.label(RichText::new(group).small().color(t.mute)); }
            let on = self.page == p;
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, name));
            if on { ui.painter().rect(r, 11, t.solid, Stroke::new(1.0, t.line), StrokeKind::Inside); }
            if resp.has_focus() { ui.painter().rect_stroke(r, 11, Stroke::new(2.0, t.gold), StrokeKind::Inside); }
            let c = if on || resp.hovered() { t.ink } else { t.mute };
            ui.painter().text(r.left_center() + vec2(20.0, 0.0), egui::Align2::CENTER_CENTER, ic, reg(16.0), c);
            ui.painter().text(r.left_center() + vec2(40.0, 0.0), egui::Align2::LEFT_CENTER, name, if on { bold(14.5) } else { reg(14.5) }, c);
            let n = match p { Page::Chats => waiting, Page::Work => due, _ => 0 };
            if n > 0 { ui.painter().circle_filled(r.right_center() - vec2(20.0, 0.0), 10.5, t.inv); ui.painter().text(r.right_center() - vec2(20.0, 0.0), egui::Align2::CENTER_CENTER, n.min(99).to_string(), bold(12.0), t.on_inv); }
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.page = p; if p == Page::Chats { self.sel = None; } }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let w = self.core.wa.lock().unwrap().clone();
            let (title, sub, color) = match w.state {
                wa::State::On if self.core.demo => ("Demonstração", "Nada é enviado".into(), t.ok),
                wa::State::On => ("WhatsApp conectado", w.me.as_deref().map(crate::rules::show_phone).unwrap_or_default(), t.ok),
                wa::State::Connecting => ("Conectando", "Aguarde um instante".into(), t.gold), wa::State::Qr => ("Leia o QR code", "Em Ajustes".into(), t.gold),
                wa::State::Off => ("Desconectado", "Clique para conectar".into(), t.alert),
            };
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
            ui.painter().rect(r, 13, t.solid, Stroke::new(1.0, if resp.hovered() || resp.has_focus() { t.mute } else { t.line }), StrokeKind::Inside);
            ui.painter().circle_filled(r.left_center() + vec2(18.0, 0.0), 4.5, color);
            line(ui, r.min + vec2(34.0, 9.0), r.width() - 44.0, title, bold(13.5), t.ink);
            line(ui, r.min + vec2(34.0, 27.0), r.width() - 44.0, &sub, reg(12.5), t.mute);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.page = Page::Settings; self.settings.tab = 0; }
            let (title, ready) = match self.core.update.lock().unwrap().clone() { update::State::Ready(v) => (format!("Versão {v} pronta"), true), update::State::Manual(v) => (format!("Nova versão {v}"), false), _ => return };
            ui.add_space(2.0);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
            ui.painter().rect(r, 13, t.solid, Stroke::new(1.0, if resp.hovered() || resp.has_focus() { t.gold } else { t.line }), StrokeKind::Inside);
            ui.painter().text(r.left_center() + vec2(18.0, 0.0), egui::Align2::CENTER_CENTER, if ready { icons::REFRESH_CW } else { icons::DOWNLOAD }, reg(15.0), t.gold_ink);
            line(ui, r.min + vec2(34.0, 9.0), r.width() - 44.0, &title, bold(13.5), t.ink);
            line(ui, r.min + vec2(34.0, 27.0), r.width() - 44.0, if ready { "Clique para reabrir" } else { "Clique para baixar" }, reg(12.5), t.mute);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.apply_update(ui.ctx(), ready); }
        });
    }
    fn apply_update(&mut self, ctx: &egui::Context, ready: bool) {
        if !ready { let _ = open::that_detached(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest")); return; }
        self.core.reopen.store(true, Ordering::Relaxed);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    fn top(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.horizontal(|ui| {
            ui.set_min_height(38.0);
            ui.label(RichText::new(NAV.iter().find(|n| n.0 == self.page).map_or("", |n| n.1)).font(bold(23.0)));
            ui.add_space(6.0);
            if matches!(self.page, Page::Work | Page::Campaigns) {
                let mut s = format!("{} de {} contatos novos hoje", self.data.cold, self.data.settings.daily_limit);
                if self.data.queue > 0 { s += &format!("  |  {} na fila", self.data.queue); if let Some(b) = &self.data.block { s += &format!("  |  {b}"); } }
                ui.label(RichText::new(s).color(t.mute));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(ui, &t, &format!("{}  Novo lead", icons::PLUS), true) { self.dialog = Some(dialogs::Dialog::lead()); }
                if icon(ui, &t, if t.dark { icons::SUN } else { icons::MOON }, if t.dark { "Usar tema claro" } else { "Usar tema escuro" }).clicked() {
                    self.t = Theme::new(!t.dark); self.t.apply(ui.ctx());
                    let dark = !t.dark;
                    self.settings.form.dark = dark;
                    self.act(|c| { let mut s = settings(c); s.dark = dark; save_settings(c, &s) });
                }
            });
        });
    }
    fn show_toasts(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|x| x.2.elapsed().as_secs() < if x.1 { 9 } else { 4 });
        if self.toasts.is_empty() { return; }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let t = self.t;
        egui::Area::new(egui::Id::unique("avisos")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -22.0]).order(egui::Order::Foreground).default_width(560.0).show(ctx, |ui| for (text, bad, _) in &self.toasts {
            ui.with_layout(Layout::top_down(Align::Center), |ui| Frame::new().fill(if *bad { t.alert } else { t.inv }).corner_radius(18).inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| { ui.add(egui::Label::new(RichText::new(text).font(bold(13.5)).color(t.on_inv)).wrap_mode(if text.chars().count() > 70 { egui::TextWrapMode::Wrap } else { egui::TextWrapMode::Extend })); }));
        });
    }
}
impl eframe::App for App {
    /// Roda também com a janela minimizada: mantém o título em dia e pisca na barra de tarefas quando chega mensagem.
    fn logic(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.refresh();
        let (focused, old) = ctx.input(|i| (i.viewport().focused.unwrap_or(false), i.viewport().title.clone()));
        if self.core.alert.swap(false, Ordering::Relaxed) && !focused { ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational)); }
        let waiting = self.data.leads.iter().filter(|l| l.waiting_since.is_some()).count();
        let title = if waiting > 0 { format!("({waiting}) Zap Connection") } else { "Zap Connection".into() };
        if old.as_deref() != Some(&title) { ctx.send_viewport_cmd(egui::ViewportCommand::Title(title)); }
        #[cfg(debug_assertions)]
        if self.robot.is_some() { ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden); ctx.request_repaint_after(std::time::Duration::from_millis(30)); }
    }
    fn ui(&mut self, ui: &mut Ui, _f: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.settings.form.ready {
            egui::CentralPanel::no_frame().frame(Frame::new().fill(self.t.bg).inner_margin(Margin::same(14))).show(ui, |ui| self.setup_page(ui));
            self.show_toasts(&ctx);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) { self.dialog = Some(dialogs::Dialog::lead()); }
        for (i, n) in NAV.iter().enumerate() { if ctx.input_mut(|x| x.consume_key(Modifiers::COMMAND, [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8][i])) { self.page = n.0; } }
        if self.dialog.is_none() && self.page == Page::Chats && self.sel.is_some() && !egui::Popup::is_any_open(&ctx) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) { self.sel = None; }

        if self.page != Page::Chats || self.sel.is_none() { self.save_form(); }
        let bg = Frame::new().fill(self.t.bg);
        egui::Panel::left("menu").exact_size(222.0).resizable(false).show_separator_line(false).frame(bg.inner_margin(Margin { left: 14, right: 6, top: 14, bottom: 14 })).show(ui, |ui| self.side(ui));
        egui::CentralPanel::no_frame().frame(bg.inner_margin(Margin { left: 10, right: 14, top: 12, bottom: 14 })).show(ui, |ui| {
            self.top(ui);
            ui.add_space(4.0);
            match self.page {
                Page::Chats => self.chats_page(ui), Page::Work => self.work_page(ui), Page::Board => self.board_page(ui), Page::Agenda => self.agenda_page(ui),
                Page::Campaigns => self.campaigns_page(ui), Page::Leads => self.leads_page(ui), Page::Results => self.results_page(ui), Page::Settings => self.settings_page(ui),
            }
        });
        self.dialogs(&ctx);
        self.show_toasts(&ctx);
        // Fora disso a tela só é redesenhada quando algo acontece.
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
    }
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) { if let Some(r) = &mut self.robot { r.step(ctx, raw); } }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.save_form(); }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { self.t.bg.to_normalized_gamma_f32() }
}
fn scroll(id: &str) -> egui::ScrollArea { egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]) }
fn full(ui: &mut Ui, t: &Theme, add: impl FnOnce(&mut Ui)) { card(t).corner_radius(CornerRadius::same(18)).show(ui, |ui| { ui.set_min_size(ui.available_size()); add(ui) }); }
