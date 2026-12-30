//! Retornos (o que aprovar e quem retomar) e Agenda.
use super::{chats::preview, dialogs::Dialog, *};
use chrono::{Datelike, Duration, Local};
use eframe::egui::{Rect, TextEdit, pos2};

impl App {
    pub fn work_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let r = ui.available_rect_before_wrap();
        let mid = r.min.x + r.width() * 0.6;
        ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(r.min, pos2(mid - 5.0, r.max.y))), |ui| full(ui, &t, |ui| {
            let drafts = self.data.drafts.clone();
            let cold: Vec<Msg> = drafts.iter().filter(|m| m.kind != "resposta").cloned().collect();
            ui.horizontal(|ui| { ui.label(h2("Para aprovar")); badge(ui, &t, drafts.len() as i64);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if cold.len() > 1 && btn(ui, &t, &format!("Aprovar {} de prospecção", cold.len()), true) {
                    let list: Vec<(i64, String)> = cold.iter().map(|m| (m.id, self.drafts.get(&m.id).unwrap_or(&m.body).trim().to_string())).filter(|x| !x.1.is_empty()).collect();
                    self.act(|c| { for (id, b) in &list { c.execute("UPDATE messages SET status='fila', body=? WHERE id=? AND status='rascunho'", rusqlite::params![b, id])?; } Ok(()) });
                    self.core.toast("Aprovadas. Elas saem uma a uma, no intervalo definido em Ajustes.", false);
                }); });
            if drafts.is_empty() { empty(ui, &t, icons::CHECK_CHECK, "Nada para aprovar. Mensagens de campanha e respostas da IA aparecem aqui."); return; }
            scroll("rascunhos").show(ui, |ui| for d in &drafts {
                let Some(l) = self.data.lead(d.lead_id) else { continue };
                let (name, id) = (l.name.clone(), l.id);
                let asked = (d.kind == "resposta").then(|| self.data.last.get(&id).map(preview)).flatten();
                tile(&t).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        avatar(ui, &t, &name, 15.0);
                        if ui.add(egui::Label::new(b(&name)).sense(Sense::click()).truncate()).on_hover_cursor(CursorIcon::PointingHand).clicked() { self.open(id); }
                        ui.label(RichText::new(match d.kind.as_str() { "abordagem" => "Primeiro contato", "followup" => "Retomada", _ => "Resposta" }).small().color(t.mute));
                    });
                    if let Some(a) = asked { ui.add(egui::Label::new(RichText::new(format!("Disse: {a}")).small().color(t.mute)).wrap()); }
                    let text = self.drafts.entry(d.id).or_insert_with(|| d.body.clone());
                    ui.add(TextEdit::multiline(text).id(egui::Id::unique(("rascunho", d.id))).desired_rows(2).desired_width(f32::INFINITY).frame(Frame::NONE).margin(Margin::symmetric(0, 4)));
                    let text = text.trim().to_string();
                    actions(ui, |ui| {
                        if primary(ui, &t, "Aprovar", !text.is_empty()) { self.approve(d, &text); }
                        if btn(ui, &t, "Descartar", true) { let x = d.id; self.act(|c| { c.execute("DELETE FROM messages WHERE id=? AND status='rascunho'", [x])?; Ok(()) }); }
                    });
                });
            });
        }));
        ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(mid + 5.0, r.min.y), r.max)), |ui| full(ui, &t, |ui| {
            ui.label(h2("Retornos combinados"));
            let list = self.data.followups.clone();
            if list.is_empty() { empty(ui, &t, icons::CLOCK, "Agende um retorno na ficha do lead."); return; }
            scroll("retornos").show(ui, |ui| for f in &list {
                let Some(name) = self.data.lead(f.lead_id).map(|l| l.name.clone()) else { continue };
                tile(&t).show(ui, |ui| ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 44.0);
                        if ui.add(egui::Label::new(b(&name)).sense(Sense::click()).truncate()).on_hover_cursor(CursorIcon::PointingHand).clicked() { self.open(f.lead_id); }
                        ui.add(egui::Label::new(RichText::new(if f.auto { format!("Retomada automática se não responder ({})", f.note.to_lowercase()) } else { f.note.clone() }).small()).wrap());
                        ui.label(RichText::new(format!("{} às {}", day(f.due_at), clock(f.due_at))).small().color(if f.due_at < now() { t.alert } else { t.mute }));
                    });
                    let (i, tip, st) = if f.auto { (icons::X, "Cancelar a retomada", "cancelado") } else { (icons::CHECK, "Marcar como feito", "feito") };
                    if icon(ui, &t, i, tip).clicked() { let id = f.id; self.act(|c| { c.execute("UPDATE followups SET status=? WHERE id=?", rusqlite::params![st, id])?; Ok(()) }); }
                }));
            });
        }));
    }

    pub fn agenda_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let today = Local::now().date_naive();
        let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64) + Duration::weeks(self.week);
        full(ui, &t, |ui| {
            ui.horizontal(|ui| {
                if icon(ui, &t, icons::ARROW_LEFT, "Semana anterior").clicked() { self.week -= 1; }
                if btn(ui, &t, "Esta semana", self.week != 0) { self.week = 0; }
                if icon(ui, &t, icons::CHEVRON_RIGHT, "Próxima semana").clicked() { self.week += 1; }
                ui.label(h2(format!("{} a {}", monday.format("%d/%m"), (monday + Duration::days(6)).format("%d/%m/%Y"))));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new("Para marcar uma reunião, abra a ficha do lead.").small().color(t.mute)));
            });
            ui.add_space(6.0);
            let meets = self.data.meetings.clone();
            ui.columns(7, |cols| for (i, ui) in cols.iter_mut().enumerate() {
                let d = monday + Duration::days(i as i64);
                ui.set_min_height(ui.available_height());
                let r = ui.available_rect_before_wrap();
                ui.painter().rect_filled(r, 12, if d == today { t.solid } else { t.sunk });
                if d == today { ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(10.0, 0.0), vec2(26.0, 3.0)), 1, t.gold); }
                ui.add_space(10.0);
                ui.horizontal(|ui| { ui.add_space(10.0); ui.label(RichText::new(["seg.", "ter.", "qua.", "qui.", "sex.", "sáb.", "dom."][i]).color(t.mute)); ui.label(b(d.format("%d").to_string())); });
                let mut list: Vec<&Meeting> = meets.iter().filter(|m| at(m.starts_at).date_naive() == d && m.status != "cancelada").collect();
                list.sort_by_key(|m| m.starts_at);
                for m in list {
                    let name = self.data.lead(m.lead_id).map(|l| l.name.clone()).unwrap_or_default();
                    Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(10).inner_margin(Margin::same(9)).outer_margin(Margin::symmetric(6, 0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(b(format!("{} a {}", clock(m.starts_at), clock(m.starts_at + m.minutes * 60_000))).size(13.0));
                        ui.add(egui::Label::new(RichText::new(&m.title).small()).wrap().halign(Align::LEFT));
                        if ui.add(egui::Label::new(RichText::new(name).small().color(t.mute).underline()).sense(Sense::click()).truncate()).on_hover_cursor(CursorIcon::PointingHand).clicked() { self.open(m.lead_id); }
                        if !m.place.is_empty() { ui.add(egui::Label::new(RichText::new(&m.place).small().color(t.mute)).truncate()); }
                        match m.status.as_str() {
                            "realizada" => { ui.label(RichText::new(format!("{}  Realizada", icons::CHECK)).small().color(t.ok)); }
                            "faltou" => { ui.label(RichText::new("Não compareceu").small().color(t.alert)); }
                            _ => { let more = ui.add(egui::Label::new(RichText::new(format!("Opções {}", icons::CHEVRON_DOWN)).small()).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand);
                                egui::Popup::menu(&more).show(|ui| {
                                    for (n, st) in [("Aconteceu", "realizada"), ("Não compareceu", "faltou"), ("Cancelar reunião", "cancelada")] { if ui.button(n).clicked() { let id = m.id; self.act(|c| { c.execute("UPDATE meetings SET status=? WHERE id=?", rusqlite::params![st, id])?; Ok(()) }); } }
                                    if ui.button("Remarcar").clicked() { self.dialog = Some(Dialog::Meeting { id: Some(m.id), lead: m.lead_id, title: m.title.clone(), when: date_text(m.starts_at), minutes: m.minutes, place: m.place.clone() }); }
                                }); }
                        }
                    });
                }
            });
        });
    }
}
