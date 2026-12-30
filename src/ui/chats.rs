//! Conversas: quem espera resposta, a conversa e a ficha do lead.
use super::{dialogs::Dialog, *};
use crate::rules::*;
use eframe::egui::{Align2, Color32, Rect, TextEdit, pos2};

#[derive(Default)]
pub struct State { tab: u8, query: String, form: Option<Form>, reply: Option<i64>, focus: bool, narrow: bool, sheet: bool, images: HashMap<String, Option<egui::TextureHandle>>, hint: String }
/// Ficha em edição: `base` é o que veio do banco, para gravar só o que a pessoa mudou.
struct Form { f: Lead, base: Lead, phone: String, value: String }
impl Form {
    fn new(l: &Lead) -> Self { Self { f: l.clone(), base: l.clone(), phone: l.phone.as_deref().map(show_phone).unwrap_or_default(), value: value_text(l.value) } }
    fn dirty(&self) -> bool { self.f != self.base || self.value != value_text(self.base.value) || self.phone != self.base.phone.as_deref().map(show_phone).unwrap_or_default() }
}
fn value_text(v: i64) -> String { if v == 0 { String::new() } else { money(v).trim_start_matches("R$").trim().to_string() } }
impl State { pub fn opened(&mut self) { self.focus = true; self.sheet = false; self.reply = None; self.hint.clear(); } }
pub fn source_name(s: &str) -> &str { match s { "osm" => "OpenStreetMap", "google" => "Google Places", "whatsapp" => "WhatsApp", "csv" => "Planilha", "manual" => "Cadastro manual", s => s } }

impl App {
    pub fn chats_page(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        let wide = full.width() > 900.0;
        let list = Rect::from_min_max(full.min, pos2(full.min.x + if wide { 310.0 } else { 270.0 }, full.max.y));
        let mut main = Rect::from_min_max(pos2(list.max.x + 10.0, full.min.y), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| card(&self.t.clone()).inner_margin(Margin::same(10)).show(ui, |ui| { ui.set_min_size(ui.available_size()); self.chat_list(ui) }));
        let Some(id) = self.sel else { ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| self.waiting_view(ui)); return };
        self.chats.narrow = !wide;
        // Em janela estreita a ficha ocupa o lugar da conversa.
        if !wide && self.chats.sheet { ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| self.lead_panel(ui, id)); return; }
        if self.panel && wide {
            let p = Rect::from_min_max(pos2(main.max.x - 290.0, main.min.y), main.max);
            main.max.x = p.min.x - 10.0;
            ui.scope_builder(egui::UiBuilder::new().max_rect(p), |ui| self.lead_panel(ui, id));
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(main), |ui| self.chat(ui, id));
    }
    fn chat_list(&mut self, ui: &mut Ui) {
        let t = self.t;
        let has = |l: &&Lead| l.last_at.is_some();
        let (w, n) = (self.data.leads.iter().filter(|l| l.waiting_since.is_some()).count(), self.data.leads.iter().filter(has).count());
        tabs(ui, &t, &mut self.chats.tab, &[(0, format!("Todas {n}")), (1, format!("Esperando {w}"))]);
        let r = ui.add(TextEdit::singleline(&mut self.chats.query).hint_text(format!("{}  Buscar conversa", icons::SEARCH)).desired_width(f32::INFINITY).margin(Margin::symmetric(12, 9)));
        if ui.ctx().input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) { r.request_focus(); }
        let q = plain(self.chats.query.trim());
        let digits: String = q.chars().filter(char::is_ascii_digit).collect();
        let mut rows: Vec<&Lead> = self.data.leads.iter().filter(has).filter(|l| self.chats.tab == 0 || l.waiting_since.is_some())
            .filter(|l| q.is_empty() || plain(&l.name).contains(&q) || plain(&l.contact_name).contains(&q) || (digits.len() > 3 && l.phone.as_ref().is_some_and(|p| p.contains(&digits)))).collect();
        if self.chats.tab == 1 { rows.sort_by_key(|l| l.waiting_since); }
        if rows.is_empty() { empty(ui, &t, icons::MESSAGE_CIRCLE, if q.is_empty() { "Nenhuma conversa aqui" } else { "Nada encontrado" }); return; }
        let mut open = None;
        ui.spacing_mut().item_spacing.y = 2.0;
        scroll("conversas").show_rows(ui, 74.0, rows.len(), |ui, range| for l in &rows[range] {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
            if self.sel == Some(l.id) || resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, 13, if self.sel == Some(l.id) { t.solid } else { t.sunk }); }
            paint_avatar(ui, &t, r.left_center() + vec2(31.0, 0.0), 21.0, &l.name, l.waiting_since);
            let (x, rx) = (r.min.x + 63.0, r.max.x - 10.0);
            let (when, c) = match l.waiting_since { Some(w) => (ago(w), if now() - w > 3_600_000 { t.alert } else { t.gold_ink }), None => (short(l.last_at.unwrap_or(0)), t.mute) };
            let tw = right(ui, pos2(rx, r.min.y + 12.0), &when, if l.waiting_since.is_some() { bold(12.5) } else { reg(12.5) }, c);
            line(ui, pos2(x, r.min.y + 9.0), rx - x - tw - 8.0, &l.name, bold(14.5), t.ink);
            let m = self.data.last.get(&l.id);
            let (mut px, mut end) = (x, rx);
            if l.unread > 0 { let c = pos2(rx - 10.0, r.min.y + 38.0); ui.painter().circle_filled(c, 9.5, t.inv); ui.painter().text(c, Align2::CENTER_CENTER, l.unread.min(99).to_string(), bold(11.5), t.on_inv); end -= 26.0; }
            if l.needs_human { ui.painter().text(pos2(end, r.min.y + 38.0), Align2::RIGHT_CENTER, icons::HAND, reg(14.0), t.alert); end -= 20.0; }
            if let Some(m) = m {
                if m.dir == "out" { let (i, c) = status_icon(&t, &m.status); ui.painter().text(pos2(px, r.min.y + 38.0), Align2::LEFT_CENTER, i, reg(13.0), c); px += 19.0; }
                line(ui, pos2(px, r.min.y + 29.0), end - px, &preview(m), if l.unread > 0 { bold(13.5) } else { reg(13.5) }, if l.unread > 0 { t.ink } else { t.mute });
            }
            line(ui, pos2(x, r.min.y + 50.0), 130.0, if l.opt_out { "Não quer mensagens" } else { stage_name(&l.stage) }, reg(12.5), t.mute);
            if l.value > 0 { right(ui, pos2(rx, r.min.y + 50.0), &money(l.value), bold(12.5), t.ink); }
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { open = Some(l.id); }
        });
        if let Some(id) = open { self.open(id); }
    }
    /// Sem conversa aberta: uma régua de tempo com quem está esperando.
    fn waiting_view(&mut self, ui: &mut Ui) {
        let t = self.t;
        let mut w: Vec<Lead> = self.data.leads.iter().filter(|l| l.waiting_since.is_some()).cloned().collect();
        w.sort_by_key(|l| l.waiting_since);
        ui.add_space(14.0);
        let n = w.len();
        ui.label(RichText::new(match n { 0 => "Ninguém esperando resposta".into(), 1 => "1 pessoa espera resposta".into(), n => format!("{n} pessoas esperam resposta") }).font(reg(34.0)));
        ui.add_space(6.0);
        let mut open = None;
        card(&t).show(ui, |ui| {
            let width = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(width, 210.0), Sense::hover());
            let (x0, x1, base) = (r.min.x + 30.0, r.max.x - 30.0, r.max.y - 34.0);
            // Escala: 0, 15 min, 1 h, 4 h, 24 h ou mais, em partes iguais.
            const STOPS: [(f32, &str); 5] = [(0.0, "agora"), (15.0, "15 min"), (60.0, "1 hora"), (240.0, "4 horas"), (1440.0, "1 dia ou mais")];
            let place = |min: f32| { for i in 0..4 { if min <= STOPS[i + 1].0 { return (i as f32 + (min - STOPS[i].0) / (STOPS[i + 1].0 - STOPS[i].0)) / 4.0; } } 1.0 };
            let xs: Vec<f32> = w.iter().map(|l| x0 + (x1 - x0) * place((now() - l.waiting_since.unwrap_or(0)) as f32 / 60_000.0)).collect();
            for i in 0..=80 {
                let x = x0 + (x1 - x0) * i as f32 / 80.0;
                let near = xs.iter().map(|p| (p - x).abs()).fold(f32::MAX, f32::min);
                let lift = (1.0 - near / 44.0).max(0.0);
                let c = if lift > 0.0 { if i > 40 { t.alert } else { t.gold } } else { t.line };
                ui.painter().line_segment([pos2(x, base), pos2(x, base - 9.0 - 22.0 * lift * lift)], Stroke::new(2.0, c));
            }
            for (i, s) in STOPS.iter().enumerate() { ui.painter().text(pos2(x0 + (x1 - x0) * i as f32 / 4.0, base + 10.0), [Align2::LEFT_TOP, Align2::CENTER_TOP, Align2::CENTER_TOP, Align2::CENTER_TOP, Align2::RIGHT_TOP][i], s.1, reg(12.5), t.mute); }
            let mut placed: Vec<egui::Pos2> = vec![];
            for (l, x) in w.iter().zip(&xs).take(24) {
                let mut p = pos2(*x, base - 60.0);
                while placed.iter().any(|q| (*q - p).length() < 50.0) && p.y > r.min.y + 30.0 { p.y -= 12.0; }
                placed.push(p);
                let resp = ui.interact(Rect::from_center_size(p, vec2(48.0, 48.0)), ui.scope_id().with(("face", l.id)), Sense::click()).on_hover_text(format!("{}, espera há {}", l.name, ago(l.waiting_since.unwrap_or(0)))).on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
                paint_avatar(ui, &t, p, if resp.hovered() { 25.0 } else { 22.0 }, &l.name, l.waiting_since);
                if resp.clicked() { open = Some(l.id); }
            }
            if w.is_empty() { ui.painter().text(r.center() - vec2(0.0, 20.0), Align2::CENTER_CENTER, "Quando alguém escrever, aparece aqui pelo tempo de espera.", reg(14.5), t.mute); }
        });
        if !w.is_empty() {
            ui.add_space(4.0);
            card(&t).inner_margin(Margin::same(8)).show(ui, |ui| { ui.set_min_height(ui.available_height()); ui.spacing_mut().item_spacing.y = 0.0; scroll("espera").show(ui, |ui| for l in &w {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
                if resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, 11, t.sunk); }
                paint_avatar(ui, &t, r.left_center() + vec2(26.0, 0.0), 16.0, &l.name, l.waiting_since);
                line(ui, r.min + vec2(54.0, 17.0), 180.0, &l.name, bold(14.0), t.ink);
                line(ui, r.min + vec2(246.0, 17.0), r.width() - 340.0, &self.data.last.get(&l.id).map(preview).unwrap_or_default(), reg(14.0), t.mute);
                right(ui, r.right_top() + vec2(-14.0, 17.0), &ago(l.waiting_since.unwrap_or(0)), bold(13.0), if now() - l.waiting_since.unwrap_or(0) > 3_600_000 { t.alert } else { t.gold_ink });
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { open = Some(l.id); }
            }) });
        }
        if let Some(id) = open { self.open(id); }
    }

    fn chat(&mut self, ui: &mut Ui, id: i64) {
        let t = self.t;
        let Some(l) = self.data.lead(id).cloned() else { return };
        if l.unread > 0 && ui.ctx().input(|i| i.focused) { wa::mark_read(&self.core, &l); }
        full(ui, &t, |ui| {
            ui.horizontal(|ui| {
                avatar(ui, &t, &l.name, 19.0);
                ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 1.0; ui.add(egui::Label::new(b(&l.name).size(15.5)).truncate());
                    ui.label(RichText::new([l.contact_name.clone(), l.phone.as_deref().map(show_phone).unwrap_or_else(|| "Sem telefone".into())].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")).small().color(t.mute)); });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, &t, icons::CIRCLE_USER_ROUND, "Mostrar ou esconder a ficha").clicked() { if self.chats.narrow { self.chats.sheet = true; } else { self.panel = !self.panel; } }
                    let more = icon(ui, &t, icons::CHEVRON_DOWN, "Mais ações");
                    egui::Popup::menu(&more).show(|ui| {
                        ui.set_min_width(210.0);
                        if !l.opt_out && ui.button(format!("{}  Não quer mensagens", icons::BAN)).clicked() { self.act(|c| opt_out(c, id)); }
                        if l.opt_out && ui.button(format!("{}  Voltar a permitir mensagens", icons::CHECK)).clicked() { self.act(|c| { c.execute("UPDATE leads SET opt_out=0, ai_on=1 WHERE id=?", [id])?; log(c, "descadastro", "Contato liberado de novo", Some(id)) }); }
                        if l.waiting_since.is_some() && ui.button(format!("{}  Não precisa de resposta", icons::CHECK)).clicked() { self.act(|c| { c.execute("UPDATE leads SET waiting_since=NULL, needs_human=0 WHERE id=?", [id])?; Ok(()) }); }
                        if ui.button(format!("{}  Não é lead, ignorar contato", icons::EYE_OFF)).clicked() { self.dialog = Some(Dialog::Confirm { title: "Ignorar este contato?".into(), text: "As próximas mensagens dele não entram mais no CRM. As conversas no celular não mudam.".into(), ok: "Ignorar".into(), id, what: "ignorar" }); }
                        if ui.button(format!("{}  Excluir lead", icons::TRASH_2)).clicked() { self.dialog = Some(Dialog::Confirm { title: format!("Excluir {}?", l.name), text: "A ficha e as mensagens guardadas neste computador serão apagadas. Não dá para desfazer.".into(), ok: "Excluir".into(), id, what: "excluir" }); }
                    });
                    let mut ai = l.ai_on;
                    if self.core.ai_on() && !l.opt_out && self.data.settings.autonomy != "manual" && ui.checkbox(&mut ai, "IA responde").changed() { self.act(|c| { c.execute("UPDATE leads SET ai_on=? WHERE id=?", rusqlite::params![ai, id])?; Ok(()) }); }
                });
            });
            ui.add_space(2.0);
            let draft = self.data.msgs.iter().find(|m| m.status == "rascunho").cloned();
            let bottom = egui::Panel::bottom("escrever").resizable(false).show_separator_line(false).frame(Frame::new().inner_margin(Margin { top: 8, ..Default::default() }));
            bottom.show(ui, |ui| match (&draft, l.opt_out) {
                (_, true) => { ui.label(RichText::new(format!("{}  Este contato pediu para não receber mensagens.", icons::BAN)).color(t.mute)); }
                (Some(d), _) => self.draft_box(ui, d), (None, _) => self.composer(ui, &l),
            });
            let msgs = std::mem::take(&mut self.data.msgs);
            ui.spacing_mut().item_spacing.y = 5.0;
            scroll("mensagens").id_salt(id).stick_to_bottom(true).show(ui, |ui| {
                let mut last = None;
                for m in msgs.iter().filter(|m| m.status != "rascunho") {
                    let d = at(m.created_at).date_naive();
                    if last != Some(d) { last = Some(d); ui.vertical_centered(|ui| { ui.add_space(6.0); pill(ui, &day(m.created_at), t.solid, t.mute); ui.add_space(4.0); }); }
                    self.bubble(ui, m, &msgs);
                }
                if msgs.is_empty() { empty(ui, &t, icons::MESSAGE_CIRCLE, "Ainda não há mensagens com este lead."); }
            });
            self.data.msgs = msgs;
        });
    }
    fn bubble(&mut self, ui: &mut Ui, m: &Msg, all: &[Msg]) {
        let t = self.t;
        let out = m.dir == "out";
        let max = (ui.available_width() * 0.72).min(520.0);
        let (fill, ink, soft) = if out { let f = if t.dark { t.solid } else { t.inv }; let i = if t.dark { t.ink } else { t.on_inv }; (f, i, i.gamma_multiply(0.62)) } else { (if t.dark { t.sunk } else { t.solid }, t.ink, t.mute) };
        let quoted = m.quoted_id.and_then(|q| all.iter().find(|x| x.id == q)).map(|q| ui.painter().layout(preview(q).chars().take(120).collect(), reg(12.5), soft, max - 42.0));
        let head = match m.author.as_str() { "ia" => "Lumen AI", "modelo" => "Modelo da campanha", "celular" => "Pelo celular", _ => "" };
        let head = (!head.is_empty()).then(|| ui.painter().layout_no_wrap(head.into(), bold(11.5), soft));
        let image = m.media.as_ref().filter(|_| matches!(m.r#type.as_str(), "image" | "sticker")).and_then(|f| self.texture(ui, f));
        let img = image.as_ref().map(|i| { let s = i.resolution_vec2(); s * (280.0 / s.x.max(1.0)).min(260.0 / s.y.max(1.0)).min(1.0) });
        let file = (m.r#type != "text" && image.is_none()).then(|| {
            let n = m.filename.clone().unwrap_or_else(|| match m.r#type.as_str() { "audio" => "Áudio", "video" => "Vídeo", "image" => "Imagem", "sticker" => "Figurinha", _ => "Arquivo" }.into());
            ui.painter().layout(format!("{}  {n}{}", match m.r#type.as_str() { "audio" => icons::MIC, "video" => icons::PLAY, "image" | "sticker" => icons::IMAGE, _ => icons::FILE_TEXT }, if m.media.is_none() { " (arquivo indisponível)" } else { "" }), bold(13.5), ink, max - 28.0)
        });
        let body = (!m.body.is_empty()).then(|| ui.painter().layout(m.body.clone(), reg(14.5), ink, max - 28.0));
        let (si, sc) = status_icon(&t, &m.status);
        let sc = if out && sc == t.mute { soft } else { sc };
        let foot = if out { format!("{}  {si}", clock(m.created_at)) } else { clock(m.created_at) };
        let foot = ui.painter().layout_no_wrap(foot, reg(11.5), if m.status == "lida" || m.status == "falhou" { sc } else { soft });
        let mut w = foot.size().x;
        let mut y = 9.0;
        for g in [&head, &file, &body].into_iter().flatten() { w = w.max(g.size().x); y += g.size().y + 3.0; }
        if let Some(q) = &quoted { w = w.max(q.size().x + 12.0); y += q.size().y + 8.0; }
        if let Some(s) = img { w = w.max(s.x); y += s.y + 6.0; }
        let size = vec2(w + 26.0, y + foot.size().y + 7.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y + if m.reaction.is_some() { 12.0 } else { 0.0 }), Sense::hover());
        let r = Rect::from_min_size(pos2(if out { row.max.x - size.x - 8.0 } else { row.min.x }, row.min.y), size);
        let resp = ui.interact(r, ui.scope_id().with(("msg", m.id)), Sense::click());
        ui.painter().rect(r, CornerRadius { nw: 14, ne: 14, sw: if out { 14 } else { 4 }, se: if out { 4 } else { 14 } }, fill, if out { Stroke::NONE } else { Stroke::new(1.0, t.line) }, StrokeKind::Inside);
        let mut p = r.min + vec2(13.0, 9.0);
        if let Some(g) = head { let h = g.size().y + 3.0; ui.painter().galley(p, g, soft); p.y += h; }
        if let Some(g) = quoted { let h = g.size().y; ui.painter().rect_filled(Rect::from_min_size(p, vec2(2.5, h + 2.0)), 1, t.gold); ui.painter().galley(p + vec2(10.0, 1.0), g, soft); p.y += h + 8.0; }
        if let (Some(i), Some(s)) = (&image, img) { ui.painter().image(i.id(), Rect::from_min_size(p, s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); p.y += s.y + 6.0; }
        for g in [file, body].into_iter().flatten() { let h = g.size().y + 3.0; ui.painter().galley(p, g, ink); p.y += h; }
        ui.painter().galley(pos2(r.max.x - 12.0 - foot.size().x, r.max.y - foot.size().y - 6.0), foot, soft);
        if let Some(e) = &m.reaction { let c = pos2(r.min.x + 20.0, r.max.y + 2.0); ui.painter().circle(c, 11.0, t.panel, Stroke::new(1.0, t.line)); ui.painter().text(c, Align2::CENTER_CENTER, e, reg(12.0), t.ink); }
        let resp = if let Some(e) = &m.error { resp.on_hover_text(e) } else { resp };
        if resp.clicked() && let Some(f) = &m.media { self.open_file(f); }
        resp.context_menu(|ui| {
            if m.wa_id.is_some() && ui.button(format!("{}  Responder", icons::REPLY)).clicked() { self.chats.reply = Some(m.id); self.chats.focus = true; }
            if !m.body.is_empty() && ui.button(format!("{}  Copiar texto", icons::COPY)).clicked() { ui.ctx().copy_text(m.body.clone()); }
            if let Some(f) = &m.media && ui.button(format!("{}  Abrir arquivo", icons::EXTERNAL_LINK)).clicked() { self.open_file(f); }
            if m.status == "falhou" && ui.button(format!("{}  Tentar de novo", icons::REFRESH_CW)).clicked() { let id = m.id; self.act(|c| { c.execute("UPDATE messages SET status='fila', error=NULL, wa_id=NULL WHERE id=?", [id])?; Ok(()) }); }
            if matches!(m.status.as_str(), "fila" | "falhou") && ui.button(format!("{}  Remover", icons::TRASH_2)).clicked() { let id = m.id; self.act(|c| { c.execute("DELETE FROM messages WHERE id=? AND status IN ('fila','falhou')", [id])?; Ok(()) }); }
        });
        if m.status == "falhou" { ui.allocate_ui_with_layout(vec2(ui.available_width(), 18.0), Layout::right_to_left(Align::Min), |ui| { ui.add_space(8.0); ui.label(RichText::new(format!("{} Clique com o botão direito para tentar de novo.", m.error.as_deref().unwrap_or("Não foi enviada."))).small().color(t.alert)); }); }
    }
    fn open_file(&mut self, f: &str) {
        let p = self.core.media(f);
        // Tipos desconhecidos nunca são executados: só mostramos onde o arquivo está.
        let r = if f.ends_with(".bin") { std::process::Command::new("explorer").arg("/select,").arg(&p).spawn().map(|_| ()) } else { open::that_detached(&p) };
        if r.is_err() { self.core.toast("Não foi possível abrir o arquivo.", true); }
    }
    fn texture(&mut self, ui: &Ui, f: &str) -> Option<egui::TextureHandle> {
        if self.chats.images.len() > 60 { self.chats.images.clear(); }
        let path = self.core.media(f);
        self.chats.images.entry(f.into()).or_insert_with(|| {
            let mut rd = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
            let mut lim = image::Limits::default(); lim.max_alloc = Some(120 << 20); rd.limits(lim);
            let i = rd.decode().ok()?.thumbnail(560, 520).to_rgba8();
            Some(ui.ctx().load_texture(f, egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i), Default::default()))
        }).clone()
    }
    /// Mensagem escrita pela IA ou pelo modelo, esperando aprovação.
    fn draft_box(&mut self, ui: &mut Ui, d: &Msg) {
        let t = self.t;
        Frame::new().fill(t.solid).stroke(Stroke::new(1.5, t.gold)).corner_radius(14).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.horizontal_top(|ui| { ui.spacing_mut().interact_size.y = 18.0; ui.label(RichText::new(icons::SPARKLES).color(t.gold_ink)); ui.add(egui::Label::new(RichText::new(if d.author == "ia" { "A Lumen AI escreveu esta mensagem. Revise antes de enviar." } else { "Mensagem do modelo. Revise antes de enviar." }).small()).wrap()); });
            let text = self.drafts.entry(d.id).or_insert_with(|| d.body.clone());
            ui.add(TextEdit::multiline(text).desired_rows(2).desired_width(f32::INFINITY).frame(Frame::NONE));
            let text = text.trim().to_string();
            actions(ui, |ui| {
                if primary(ui, &t, &format!("{}  Aprovar e enviar", icons::SEND), !text.is_empty()) { self.approve(d, &text); }
                if btn(ui, &t, "Descartar", true) { let id = d.id; self.act(|c| { c.execute("DELETE FROM messages WHERE id=? AND status='rascunho'", [id])?; Ok(()) }); }
            });
        });
    }
    pub fn approve(&mut self, d: &Msg, text: &str) {
        let (id, text) = (d.id, text.to_string());
        self.act(|c| { c.execute("UPDATE messages SET status='fila', body=?, created_at=? WHERE id=? AND status='rascunho'", rusqlite::params![text, now(), id])?; Ok(()) });
        self.drafts.remove(&id);
    }
    fn composer(&mut self, ui: &mut Ui, l: &Lead) {
        let t = self.t;
        let id = l.id;
        let cold = l.first_in_at.is_none();
        if let Some(s) = self.core.suggestion.lock().unwrap().remove(&id) { self.drafts.insert(-id, s); self.chats.focus = true; }
        if let Some(q) = self.chats.reply.and_then(|q| self.data.msgs.iter().find(|m| m.id == q)).map(preview) {
            ui.horizontal(|ui| { ui.label(RichText::new(icons::REPLY).color(t.mute)); if icon(ui, &t, icons::X, "Cancelar resposta").clicked() { self.chats.reply = None; } ui.add(egui::Label::new(RichText::new(q).small().color(t.mute)).truncate()); });
        }
        let mut text = self.drafts.remove(&-id).unwrap_or_default();
        let mut go = false;
        Frame::new().fill(t.solid).stroke(Stroke::new(1.0, t.line)).corner_radius(14).inner_margin(Margin::same(10)).show(ui, |ui| {
            let e = scroll("texto").auto_shrink([false, true]).max_height(150.0).show(ui, |ui| ui.add(TextEdit::multiline(&mut text).id(egui::Id::unique(("texto", id))).hint_text("Escreva uma mensagem").desired_rows(1).desired_width(f32::INFINITY).frame(Frame::NONE)
                .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)))).inner;
            if std::mem::take(&mut self.chats.focus) { e.request_focus(); }
            go = e.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
            ui.horizontal(|ui| {
                if icon(ui, &t, icons::PAPERCLIP, "Enviar arquivo").clicked() { self.attach(id, text.trim().to_string()); text.clear(); }
                if self.core.ai_on() {
                    let busy = self.core.is_busy(&format!("ia{id}"));
                    if btn(ui, &t, &if busy { "Escrevendo".to_string() } else { format!("{}  Sugerir com IA", icons::SPARKLES) }, !busy) { engine::suggest(&self.core, id, text.trim().to_string()); }
                }
                if cold { ui.label(RichText::new(self.data.block.clone().unwrap_or_else(|| "Primeiro contato: entra na fila de prospecção".into())).small().color(t.mute)); }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| go |= primary(ui, &t, &format!("{}  Enviar", icons::SEND), !text.trim().is_empty() && (l.phone.is_some() || l.jid.is_some())));
            });
        });
        if go && !text.trim().is_empty() && (l.phone.is_some() || l.jid.is_some()) {
            let q = self.chats.reply.take();
            self.act(|c| queue_message(c, &Out { lead_id: id, body: text.trim(), kind: "resposta", author: "usuario", quoted_id: q, ..Default::default() }));
            text.clear();
            self.chats.focus = true;
        }
        if !text.is_empty() { self.drafts.insert(-id, text); }
    }
    fn attach(&mut self, id: i64, caption: String) {
        let core = self.core.clone();
        self.core.task("anexo", async move {
            let Some(f) = rfd::AsyncFileDialog::new().set_title("Escolha o arquivo").pick_file().await else { return Ok(()) };
            let p = f.path().to_path_buf();
            if std::fs::metadata(&p)?.len() > 60 << 20 { anyhow::bail!("O arquivo passa de 60 MB."); }
            let (ty, mime) = wa::mime_of(&p);
            let name = wa::save_file(&core, &std::fs::read(&p)?, wa::extension(mime))?;
            let original = f.file_name();
            queue_message(&core.db(), &Out { lead_id: id, body: &caption, kind: "resposta", author: "usuario", file: Some((ty, &name, mime, &original)), ..Default::default() })?;
            Ok(())
        });
    }

    fn lead_panel(&mut self, ui: &mut Ui, id: i64) {
        let t = self.t;
        let Some(l) = self.data.lead(id).cloned() else { return };
        if self.chats.form.as_ref().is_some_and(|f| f.base.id != id) { self.save_form(); }
        let mut form = self.chats.form.take().filter(Form::dirty).unwrap_or_else(|| Form::new(&l));
        let mut save = false;
        let (camp, meets, dues) = (l.campaign_id.and_then(|c| self.data.campaigns.iter().find(|x| x.id == c)).map(|c| c.name.clone()),
            self.data.meetings.iter().filter(|m| m.lead_id == id && m.status == "agendada").cloned().collect::<Vec<_>>(), self.data.followups.iter().filter(|m| m.lead_id == id).cloned().collect::<Vec<_>>());
        full(ui, &t, |ui| { scroll("ficha").show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 6.0);
            ui.horizontal(|ui| { if self.chats.narrow && icon(ui, &t, icons::ARROW_LEFT, "Voltar à conversa").clicked() { self.chats.sheet = false; } ui.label(h2("Ficha")); temp(ui, &t, &l.temperature); if l.needs_human { pill(ui, "Pede uma pessoa", t.alert, t.on_inv); } });
            let stages: Vec<(&str, &str)> = crate::rules::STAGES.to_vec();
            let mut st = l.stage.clone();
            if choose(ui, &t, "Etapa", &mut st, &stages) { self.move_to(id, &st); }
            let f = &mut form.f;
            save |= field_hint(ui, &t, "Valor (R$)", &mut form.value, "0").lost_focus();
            for (label, v) in [("Precisa de", &mut f.need), ("Orçamento", &mut f.budget), ("Urgência", &mut f.urgency), ("Próximo passo", &mut f.next_step)] { save |= field(ui, &t, label, v).lost_focus(); }
            ui.horizontal(|ui| {
                if btn(ui, &t, &format!("{}  Reunião", icons::CALENDAR_PLUS), true) { self.dialog = Some(Dialog::meeting(id)); }
                if btn(ui, &t, &format!("{}  Retorno", icons::CLOCK), true) { self.dialog = Some(Dialog::followup(id)); }
            });
            for m in &meets { ui.label(RichText::new(format!("{}  {} às {}, {}", icons::CALENDAR_DAYS, day(m.starts_at), clock(m.starts_at), m.title)).small()); }
            for d in &dues { ui.label(RichText::new(format!("{}  {} às {}, {}", icons::CLOCK, day(d.due_at), clock(d.due_at), if d.auto { "retomada automática" } else { &d.note })).small().color(if d.due_at < now() { t.alert } else { t.mute })); }
            ui.add_space(8.0);
            ui.label(h2("Contato"));
            for (label, v) in [("Nome", &mut f.name), ("Telefone", &mut form.phone), ("Pessoa de contato", &mut f.contact_name), ("Cargo", &mut f.contact_role), ("E-mail", &mut f.email), ("Site", &mut f.website), ("Instagram", &mut f.instagram), ("Endereço", &mut f.address), ("Cidade", &mut f.city)] { save |= field(ui, &t, label, v).lost_focus(); }
            save |= area(ui, &t, "Anotações", &mut f.notes, 3).lost_focus();
            ui.horizontal_wrapped(|ui| {
                if l.website.contains('.') && btn(ui, &t, "Abrir site", true) { let u = &l.website; web(ui, &if u.starts_with("http://") || u.starts_with("https://") { u.clone() } else { format!("https://{u}") }); }
                if btn(ui, &t, "Decisor no LinkedIn", true) { web(ui, &format!("https://www.google.com/search?q={}", encode(&format!("site:linkedin.com/in \"{}\" {} dono OR sócio OR diretor", l.name, l.city)))); }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| { ui.label(h2("Prioridade")); ui.label(RichText::new(l.score.to_string()).font(bold(17.0)).color(t.gold_ink)); });
            for (r, p) in serde_json::from_str::<Vec<(String, i64)>>(&l.score_reasons).unwrap_or_default() { ui.horizontal(|ui| { ui.add(egui::Label::new(RichText::new(r).small().color(t.mute)).wrap()); ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(format!("+{p}")).small())); }); }
            ui.label(RichText::new(format!("Origem: {}{}", source_name(&l.source), camp.map(|c| format!(", campanha {c}")).unwrap_or_default())).small().color(t.mute));
            if !l.lost_reason.is_empty() { ui.label(RichText::new(format!("Motivo da perda: {}", l.lost_reason)).small().color(t.mute)); }
            ui.add_space(8.0);
            ui.label(h2("Histórico"));
            for e in &self.data.events { ui.label(RichText::new(format!("{} {}  {}", day(e.created_at), clock(e.created_at), match e.r#type.as_str() { "etapa" => format!("Etapa: {}", e.detail), "ia_erro" => format!("IA: {}", e.detail), _ => e.detail.clone() })).small().color(t.mute)); }
        }); });
        self.chats.form = Some(form);
        if save { self.save_form(); }
    }
    /// Grava os campos alterados na ficha. Também é chamada ao trocar de conversa ou de tela.
    pub fn save_form(&mut self) {
        let Some(Form { f, base, phone, value }) = self.chats.form.take().filter(Form::dirty) else { return };
        let id = base.id;
        let cols = [("name", &f.name, &base.name), ("need", &f.need, &base.need), ("budget", &f.budget, &base.budget), ("urgency", &f.urgency, &base.urgency), ("next_step", &f.next_step, &base.next_step), ("contact_name", &f.contact_name, &base.contact_name),
            ("contact_role", &f.contact_role, &base.contact_role), ("email", &f.email, &base.email), ("website", &f.website, &base.website), ("instagram", &f.instagram, &base.instagram), ("address", &f.address, &base.address), ("city", &f.city, &base.city), ("notes", &f.notes, &base.notes)];
        self.act(|c| {
            for (col, v, old) in cols { if v != old && !(col == "name" && v.trim().is_empty()) { c.execute(&format!("UPDATE leads SET {col}=? WHERE id=?"), rusqlite::params![v.trim(), id])?; } }
            rescore(c, id)
        });
        if value != value_text(base.value) { match if value.trim().is_empty() { Some(0) } else { parse_money(&value) } { Some(v) => { self.act(|c| { c.execute("UPDATE leads SET value=? WHERE id=?", [v, id])?; Ok(()) }); } None => self.core.toast("Valor inválido.", true) } }
        if phone != base.phone.as_deref().map(show_phone).unwrap_or_default() { self.set_phone(id, &phone); }
        if let Ok(d) = Data::load(&self.core, self.sel, self.page) { self.data = d; }
    }
    fn set_phone(&mut self, id: i64, raw: &str) {
        if raw.trim().is_empty() { self.act(|c| { c.execute("UPDATE leads SET phone=NULL, phone_key=NULL, jid=NULL WHERE id=?", [id])?; rescore(c, id) }); return; }
        let Some(p) = normalize_phone(raw) else { self.core.toast("Telefone inválido. Use DDD e número.", true); return };
        self.act(|c| { if find_by_phone(c, &p)?.is_some_and(|o| o.id != id) { anyhow::bail!("Outro lead já usa este telefone."); }
            c.execute("UPDATE leads SET phone=?, phone_key=?, jid=NULL WHERE id=?", rusqlite::params![p, phone_key(&p), id])?; rescore(c, id) });
    }
    /// Muda a etapa. Perdido pede o motivo.
    pub fn move_to(&mut self, id: i64, stage: &str) {
        if stage == "perdido" { self.dialog = Some(Dialog::Lost { id, reason: String::new() }); return; }
        self.act(|c| set_stage(c, id, stage, ""));
    }
}
pub fn web(ui: &Ui, url: &str) { ui.ctx().open_url(egui::OpenUrl::new_tab(url)); }
pub fn encode(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
pub fn preview(m: &Msg) -> String {
    if !m.body.is_empty() { return m.body.clone(); }
    match m.r#type.as_str() { "image" => "Imagem", "video" => "Vídeo", "audio" => "Áudio", "sticker" => "Figurinha", _ => m.filename.as_deref().unwrap_or("Arquivo") }.into()
}
