//! Resultados dos últimos 30 dias.
use super::*;
use crate::rules::*;
use rusqlite::Connection;

#[derive(Default)]
pub struct Numbers { contacted: i64, replied: i64, qualified: i64, meetings: i64, won: i64, won_value: i64, open_value: i64, captured: i64, first_reply_min: Option<i64>, goal_contacts: i64, goal_meetings: i64, sources: Vec<(String, i64, i64, i64)>, lost: Vec<(String, i64)> }

pub fn load(c: &Connection) -> Res<Numbers> {
    use chrono::Datelike;
    let since = now() - 30 * 86_400_000;
    let month = chrono::Local::now().date_naive().with_day(1).and_then(|d| d.and_hms_opt(0, 0, 0)).and_then(|d| d.and_local_timezone(chrono::Local).earliest()).map_or(since, |d| d.timestamp_millis());
    let n = |sql: &str| count(c, sql, [since]);
    // Quem chegou a uma etapa mais adiante também passou por esta.
    let reached = "SELECT count(DISTINCT lead_id) FROM events WHERE type='etapa' AND detail IN ('Qualificado','Reunião','Proposta','Ganho') AND created_at>=?";
    let rows = |sql: &str| -> Res<Vec<(String, i64, i64, i64)>> { let mut s = c.prepare_cached(sql)?; Ok(s.query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?) };
    Ok(Numbers {
        contacted: n("SELECT count(*) FROM leads WHERE first_out_at>=?1 AND (first_in_at IS NULL OR first_in_at>first_out_at)")?, replied: n("SELECT count(*) FROM leads WHERE first_out_at>=?1 AND first_in_at>first_out_at")?,
        qualified: n(reached)?, meetings: n("SELECT count(*) FROM meetings WHERE created_at>=? AND status<>'cancelada'")?,
        won: n("SELECT count(*) FROM leads WHERE stage='ganho' AND id IN (SELECT lead_id FROM events WHERE type='etapa' AND detail='Ganho' AND created_at>=?)")?,
        won_value: n("SELECT coalesce(sum(value),0) FROM leads WHERE stage='ganho' AND id IN (SELECT lead_id FROM events WHERE type='etapa' AND detail='Ganho' AND created_at>=?)")?,
        open_value: count(c, "SELECT coalesce(sum(value),0) FROM leads WHERE stage NOT IN ('ganho','perdido')", [])?,
        captured: n("SELECT count(*) FROM leads WHERE first_in_at>=?1 AND (first_out_at IS NULL OR first_in_at<first_out_at)")?,
        first_reply_min: val(c, "SELECT avg((first_out_at-first_in_at)/60000) FROM leads WHERE first_in_at>=? AND first_out_at>first_in_at", [since])?.flatten().map(|v: f64| v as i64),
        goal_contacts: count(c, "SELECT count(*) FROM leads WHERE first_out_at>=? AND (first_in_at IS NULL OR first_in_at>first_out_at)", [month])?, goal_meetings: count(c, "SELECT count(*) FROM meetings WHERE starts_at>=? AND status='realizada'", [month])?,
        sources: rows("SELECT source, count(*), sum(first_in_at IS NOT NULL), sum(stage='ganho') FROM leads WHERE coalesce(first_out_at,first_in_at)>=? GROUP BY source ORDER BY 2 DESC LIMIT 8")?,
        lost: rows("SELECT lost_reason, count(*), 0, 0 FROM leads WHERE stage='perdido' AND lost_reason<>'' AND id IN (SELECT lead_id FROM events WHERE type='etapa' AND detail='Perdido' AND created_at>=?) GROUP BY 1 ORDER BY 2 DESC LIMIT 6")?.into_iter().map(|x| (x.0, x.1)).collect(),
    })
}
impl App {
    pub fn results_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let n = &self.data.results;
        scroll("resultados").show(ui, |ui| {
            card(&t).show(ui, |ui| ui.columns(4, |c| {
                let fact = |ui: &mut Ui, label: &str, v: String, note: &str| { ui.label(RichText::new(label).color(t.mute)); ui.label(RichText::new(v).font(reg(29.0))); ui.label(RichText::new(note).small().color(t.mute)); };
                fact(&mut c[0], "Em negociação", money(n.open_value), "Valor dos leads abertos");
                fact(&mut c[1], "Vendido em 30 dias", money(n.won_value), &format!("{} {}", n.won, if n.won == 1 { "venda" } else { "vendas" }));
                fact(&mut c[2], "Chegaram sozinhos", n.captured.to_string(), "Escreveram antes de nós");
                fact(&mut c[3], "Primeira resposta", n.first_reply_min.map_or("Sem dados".into(), |m| if m < 60 { format!("{m} min") } else { format!("{}h{:02}", m / 60, m % 60) }), "Tempo médio a quem nos procurou");
            }));
            ui.columns(2, |c| {
                card(&t).show(&mut c[0], |ui| {
                    ui.set_min_height(286.0);
                    ui.label(h2("Prospecção em 30 dias"));
                    let top = n.contacted.max(1);
                    for (name, v) in [("Contatados", n.contacted), ("Responderam", n.replied), ("Qualificados", n.qualified), ("Reuniões", n.meetings), ("Vendas", n.won)] { bar(ui, &t, name, v, top, t.ink); }
                });
                card(&t).show(&mut c[1], |ui| {
                    ui.set_min_height(286.0);
                    ui.label(h2("Metas do mês"));
                    let s = &self.data.settings;
                    bar(ui, &t, &format!("Contatos novos, meta {}", s.goal_contacts), n.goal_contacts, s.goal_contacts.max(1), t.gold);
                    bar(ui, &t, &format!("Reuniões feitas, meta {}", s.goal_meetings), n.goal_meetings, s.goal_meetings.max(1), t.gold);
                    if !n.lost.is_empty() { ui.add_space(8.0); ui.label(h2("Por que perdemos")); for (r, k) in &n.lost { ui.horizontal(|ui| { ui.label(r); ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(b(k.to_string()))); }); } }
                });
            });
            card(&t).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(h2("De onde vêm os leads"));
                if n.sources.is_empty() { ui.label(RichText::new("Os números aparecem depois das primeiras conversas.").color(t.mute)); return; }
                egui::Grid::new("origens").num_columns(4).spacing(vec2(40.0, 8.0)).show(ui, |ui| {
                    for x in ["Origem", "Conversas", "Responderam", "Vendas"] { ui.label(RichText::new(x).small().color(t.mute)); } ui.end_row();
                    for (s, a, r, w) in &n.sources { ui.label(b(super::chats::source_name(s))); for v in [a, r, w] { ui.label(v.to_string()); } ui.end_row(); }
                });
            });
        });
    }
}
fn bar(ui: &mut Ui, t: &Theme, name: &str, v: i64, top: i64, color: egui::Color32) {
    ui.horizontal(|ui| { ui.label(name); ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(b(v.to_string()))); });
    ui.add_space(-4.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
    ui.painter().rect_filled(r, 4, t.sunk);
    if v > 0 { ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2((r.width() * (v as f32 / top as f32).min(1.0)).max(7.0), 7.0)), 4, color); }
}
