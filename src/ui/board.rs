//! Funil: arraste o cartão para mudar a etapa.
use super::*;
use crate::rules::{STAGES, money};

impl App {
    pub fn board_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let mut moved = None;
        let mut open = None;
        let h = ui.available_height();
        egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| ui.horizontal_top(|ui| {
            let w = ((ui.available_width() - 7.0 * 8.0) / 8.0).max(200.0);
            for (id, name) in STAGES {
                let list: Vec<&Lead> = self.data.leads.iter().filter(|l| l.stage == id && l.list_status == "aprovado").collect();
                let sum: i64 = list.iter().map(|l| l.value).sum();
                let dragging = egui::DragAndDrop::has_payload_of_type::<i64>(ui.ctx());
                let zone = Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(16).inner_margin(Margin::same(9)).show(ui, |ui| {
                    ui.set_width(w - 20.0); ui.set_height(h - 32.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| { ui.label(b(name)); ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(list.len().to_string()).color(t.mute))); });
                        ui.label(RichText::new(if sum > 0 { money(sum) } else { " ".into() }).small().color(t.mute));
                        ui.spacing_mut().item_spacing.y = 6.0;
                        scroll(id).show_rows(ui, 74.0, list.len(), |ui, range| for l in &list[range] {
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click_and_drag());
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
                            resp.dnd_set_drag_payload(l.id);
                            let p = ui.painter();
                            p.rect(r, 11, t.solid, Stroke::new(1.0, if resp.hovered() { t.mute } else { t.line }), StrokeKind::Inside);
                            let dot = if l.waiting_since.is_some() { Some(wait_color(&t, l.waiting_since.unwrap_or(0))) } else if l.temperature == "quente" { Some(t.gold) } else { None };
                            if let Some(c) = dot { p.circle_filled(r.right_top() + vec2(-13.0, 17.0), 4.0, c); }
                            line(ui, r.min + vec2(10.0, 8.0), r.width() - 34.0, &l.name, bold(13.5), t.ink);
                            line(ui, r.min + vec2(10.0, 28.0), r.width() - 20.0, if l.need.is_empty() { &l.next_step } else { &l.need }, reg(12.5), t.mute);
                            line(ui, r.min + vec2(10.0, 48.0), r.width() - 60.0, &if l.value > 0 { money(l.value) } else { format!("Prioridade {}", l.score) }, bold(12.5), t.ink);
                            if let Some(a) = l.last_at { right(ui, r.right_top() + vec2(-10.0, 49.0), &short(a), reg(12.0), t.mute); }
                            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                            if resp.clicked() { open = Some(l.id); }
                            resp.context_menu(|ui| for (s, n) in STAGES { if s != id && ui.button(format!("Mover para {n}")).clicked() { moved = Some((l.id, s)); } });
                        });
                    });
                }).response;
                if dragging && zone.contains_pointer() { ui.painter().rect_stroke(zone.rect, 16, Stroke::new(2.0, t.gold), StrokeKind::Inside); }
                if let Some(p) = zone.dnd_release_payload::<i64>() { moved = Some((*p, id)); }
            }
        }));
        if let (Some(id), Some(p)) = (egui::DragAndDrop::payload::<i64>(ui.ctx()), ui.ctx().pointer_interact_pos()) && let Some(l) = self.data.lead(*id) {
            egui::Area::new(egui::Id::unique("arrasto")).order(egui::Order::Tooltip).fixed_pos(p + vec2(10.0, 8.0)).interactable(false).show(ui.ctx(), |ui| tile(&t).stroke(Stroke::new(1.5, t.gold)).show(ui, |ui| ui.label(b(&l.name))));
        }
        if let Some((id, s)) = moved && self.data.lead(id).is_some_and(|l| l.stage != s) { self.move_to(id, s); }
        if let Some(id) = open { self.open(id); }
    }
}
