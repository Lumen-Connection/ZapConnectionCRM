//! Campanhas: buscar empresas, aprovar a lista e escrever as primeiras mensagens.
use super::{dialogs::Dialog, *};
use crate::{rules::*, search::segment_name};
use eframe::egui::{Rect, pos2};

impl App {
    pub fn campaigns_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let r = ui.available_rect_before_wrap();
        let list = Rect::from_min_max(r.min, pos2(r.min.x + 280.0, r.max.y));
        let camps = self.data.campaigns.clone();
        if self.campaign.is_none_or(|c| !camps.iter().any(|x| x.id == c)) { self.campaign = camps.first().map(|c| c.id); }
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| full(ui, &t, |ui| {
            if primary(ui, &t, &format!("{}  Nova campanha", icons::PLUS), true) { self.dialog = Some(Dialog::campaign(&self.data.settings)); }
            ui.add_space(4.0);
            scroll("campanhas").show(ui, |ui| for c in &camps {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &c.name));
                let on = self.campaign == Some(c.id);
                if on || resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, 12, if on { t.solid } else { t.sunk }); }
                line(ui, r.min + vec2(12.0, 9.0), r.width() - 24.0, &c.name, bold(14.5), t.ink);
                let (n, a) = self.data.leads.iter().filter(|l| l.campaign_id == Some(c.id)).fold((0, 0), |(n, a), l| (n + 1, a + l.first_in_at.is_some() as i32));
                line(ui, r.min + vec2(12.0, 31.0), r.width() - 24.0, &format!("{n} empresas, {a} responderam"), reg(12.5), t.mute);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.campaign = Some(c.id); }
            });
        }));
        ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(list.max.x + 10.0, r.min.y), r.max)), |ui| full(ui, &t, |ui| match camps.iter().find(|c| Some(c.id) == self.campaign) {
            Some(c) => self.campaign_view(ui, c),
            None => empty(ui, &t, icons::RADAR, "Crie uma campanha para buscar empresas por segmento e cidade."),
        }));
    }
    fn campaign_view(&mut self, ui: &mut Ui, c: &Campaign) {
        let t = self.t;
        let id = c.id;
        let mut leads: Vec<Lead> = self.data.leads.iter().filter(|l| l.campaign_id == Some(id)).cloned().collect();
        leads.sort_by_key(|l| (l.list_status != "pendente", l.list_status == "recusado", -l.score));
        let pending: Vec<i64> = leads.iter().filter(|l| l.list_status == "pendente").map(|l| l.id).collect();
        let good: Vec<i64> = leads.iter().filter(|l| l.list_status == "pendente" && l.phone.is_some()).map(|l| l.id).collect();
        let left = crate::engine::openers_left(&self.core.db(), id);
        let drafts = self.data.drafts.iter().filter(|m| m.kind == "abordagem" && self.data.lead(m.lead_id).is_some_and(|l| l.campaign_id == Some(id))).count();
        let (searching, writing) = (self.core.is_busy(&format!("busca{id}")), self.core.is_busy(&format!("escrever{id}")));
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, &t, icons::PENCIL, "Editar campanha").clicked() { self.dialog = Some(Dialog::Campaign(c.clone(), false)); }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(h2(&c.name)).truncate());
                    ui.add(egui::Label::new(RichText::new(format!("{}, {} / {}", segment_name(&c.segment), c.city, c.uf)).color(t.mute)).truncate());
                });
            });
        });
        // Um passo por vez: buscar, aprovar, escrever, revisar.
        ui.horizontal_wrapped(|ui| {
            let next = if !good.is_empty() { 1 } else if left > 0 { 2 } else if drafts > 0 { 3 } else { 0 };
            let b = |ui: &mut Ui, n: usize, s: &str, on: bool| if n == next { primary(ui, &t, s, on) } else { btn(ui, &t, s, on) };
            if b(ui, 0, &if searching { "Buscando empresas".into() } else { format!("{}  Buscar empresas", icons::SEARCH) }, !searching) { crate::engine::find_companies(&self.core, id); }
            if btn(ui, &t, &format!("{}  Importar planilha", icons::UPLOAD), !self.core.is_busy("importar")) { super::leads::import(&self.core, Some(id)); }
            if !good.is_empty() && b(ui, 1, &format!("Aprovar {} com telefone", good.len()), true) { self.set_list(&good, "aprovado"); }
            if left > 0 && b(ui, 2, &if writing { "Escrevendo mensagens".into() } else { format!("{}  Escrever {left} mensagens", icons::SPARKLES) }, !writing) {
                let core = self.core.clone();
                self.core.task(format!("escrever{id}"), async move { let n = crate::engine::openers(&core, id).await?; core.toast(format!("{n} mensagens prontas para revisar em Retornos"), false); Ok(()) });
            }
            if drafts > 0 && b(ui, 3, &format!("Revisar {drafts} mensagens"), true) { self.page = Page::Work; }
        });
        ui.add_space(4.0);
        if leads.is_empty() { empty(ui, &t, icons::BUILDING_2, if searching { "Consultando o mapa. Isso leva alguns segundos." } else { "Nenhuma empresa ainda. Busque empresas ou importe uma planilha." }); return; }
        let mut act = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        scroll("empresas").show_rows(ui, 56.0, leads.len(), |ui, range| for l in &leads[range] {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
            if resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, 10, t.sunk); }
            ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, t.line));
            let faded = l.list_status == "recusado";
            ui.painter().text(r.left_center() + vec2(22.0, 0.0), egui::Align2::CENTER_CENTER, l.score.to_string(), bold(15.0), if faded { t.mute } else if l.score >= 70 { t.gold_ink } else { t.ink });
            let x = r.min.x + 50.0;
            let w = r.width() - 50.0;
            line(ui, pos2(x, r.min.y + 9.0), w * 0.35, &l.name, bold(14.0), if faded { t.mute } else { t.ink });
            line(ui, pos2(x, r.min.y + 30.0), w * 0.35, if l.address.is_empty() { "Endereço não informado" } else { &l.address }, reg(12.5), t.mute);
            let x2 = x + w * 0.36;
            line(ui, pos2(x2, r.min.y + 9.0), w * 0.28, &l.phone.as_deref().map(show_phone).unwrap_or_else(|| "Sem telefone".into()), reg(13.5), if l.phone.is_some() { t.ink } else { t.mute });
            line(ui, pos2(x2, r.min.y + 30.0), w * 0.28, if l.website.is_empty() { "Site não encontrado" } else { &l.website }, reg(12.5), t.mute);
            if l.list_status == "pendente" {
                ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(r.max.x - 190.0, r.min.y), r.max - vec2(6.0, 0.0))).layout(Layout::right_to_left(Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if btn(ui, &t, "Aprovar", true) { act = Some((l.id, "aprovado")); }
                    if icon(ui, &t, icons::X, "Recusar").clicked() { act = Some((l.id, "recusado")); }
                });
            } else { right(ui, pos2(r.max.x - 14.0, r.min.y + 20.0), if faded { "Recusada" } else { stage_name(&l.stage) }, reg(13.0), t.mute); }
            if resp.clicked() { act = Some((l.id, "abrir")); }
        });
        match act { Some((l, "abrir")) => self.open(l), Some((l, s)) => self.set_list(&[l], s), None => {} }
        let _ = pending;
    }
    fn set_list(&mut self, ids: &[i64], s: &str) {
        self.act(|c| { for id in ids { c.execute("UPDATE leads SET list_status=? WHERE id=?", rusqlite::params![s, id])?; } log(c, "lista", &format!("{} {}", ids.len(), if s == "aprovado" { "aprovadas" } else { "recusadas" }), None) });
    }
}
