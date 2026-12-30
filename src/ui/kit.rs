//! Peças visuais: cores, tipografia, botões, campos e avatares.
use super::icons;
use crate::db::now;
use chrono::{DateTime, Local, TimeZone};
use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

#[derive(Clone, Copy)]
pub struct Theme { pub dark: bool, pub bg: Color32, pub panel: Color32, pub solid: Color32, pub sunk: Color32, pub line: Color32, pub ink: Color32, pub mute: Color32, pub inv: Color32, pub on_inv: Color32, pub gold: Color32, pub gold_ink: Color32, pub alert: Color32, pub ok: Color32, pub read: Color32 }
const fn h(c: u32) -> Color32 { Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }
impl Theme {
    pub fn new(dark: bool) -> Self {
        if dark { Self { dark, bg: h(0x101114), panel: h(0x191b20), solid: h(0x262930), sunk: h(0x121317), line: h(0x2c2f37), ink: h(0xeeeff2), mute: h(0x9da1ac), inv: h(0xeeeff2), on_inv: h(0x131418), gold: h(0xf5c518), gold_ink: h(0xf5c518), alert: h(0xff8267), ok: h(0x4cc27b), read: h(0x62bdf5) } }
        else { Self { dark, bg: h(0xe7e8eb), panel: h(0xf7f7f8), solid: h(0xffffff), sunk: h(0xeaebee), line: h(0xd9dbdf), ink: h(0x15161a), mute: h(0x60636c), inv: h(0x17181c), on_inv: h(0xffffff), gold: h(0xf5c518), gold_ink: h(0x7a5c00), alert: h(0xbd3a22), ok: h(0x23803f), read: h(0x1f7fbf) } }
    }
    pub fn apply(self, ctx: &egui::Context) {
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.all_styles_mut(|s| {
            let v = &mut s.visuals;
            *v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
            v.panel_fill = self.bg; v.window_fill = self.panel; v.window_stroke = Stroke::new(1.0, self.line); v.window_corner_radius = CornerRadius::same(16);
            v.menu_corner_radius = CornerRadius::same(12); v.extreme_bg_color = self.solid; v.faint_bg_color = self.sunk; v.override_text_color = Some(self.ink); v.weak_text_color = Some(self.mute);
            v.selection.bg_fill = self.gold.gamma_multiply(0.45); v.selection.stroke = Stroke::new(1.5, self.gold); v.hyperlink_color = self.ink;
            for (w, bg) in [(&mut v.widgets.noninteractive, self.panel), (&mut v.widgets.inactive, self.solid), (&mut v.widgets.hovered, self.solid), (&mut v.widgets.active, self.sunk), (&mut v.widgets.open, self.solid)] {
                w.bg_fill = bg; w.weak_bg_fill = bg; w.bg_stroke = Stroke::new(1.0, self.line); w.fg_stroke = Stroke::new(1.2, self.ink); w.corner_radius = CornerRadius::same(10); w.expansion = 0.0;
            }
            // Caixas de seleção e opções usam bg_fill: precisa contrastar com o painel.
            v.widgets.inactive.bg_fill = self.mute.gamma_multiply(0.45); v.widgets.hovered.bg_fill = self.mute.gamma_multiply(0.6);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, self.mute);
            s.spacing.item_spacing = vec2(8.0, 8.0); s.spacing.button_padding = vec2(12.0, 7.0); s.spacing.interact_size.y = 34.0; s.spacing.combo_width = 120.0; s.spacing.menu_margin = Margin::same(8);
            s.interaction.selectable_labels = false; s.animation_time = 0.12;
            use egui::TextStyle::*;
            s.text_styles = [(Small, reg(12.5)), (Body, reg(14.5)), (Button, reg(14.5)), (Heading, bold(20.0)), (Monospace, FontId::monospace(13.0))].into();
        });
    }
}
pub fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let fallback = f.families[&FontFamily::Proportional].clone();
    for (n, d) in [("geist", &include_bytes!("../../assets/Geist-Regular.ttf")[..]), ("geist-b", &include_bytes!("../../assets/Geist-SemiBold.ttf")[..]), ("icons", &include_bytes!("../../assets/icons.ttf")[..])] {
        let mut d = egui::FontData::from_static(d);
        if n == "icons" { d.tweak.y_offset_factor = 0.12; d.tweak.scale = 1.12; }
        f.font_data.insert(n.into(), d.into());
    }
    let with = |a: &str| [a.to_string(), "icons".into()].into_iter().chain(fallback.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, with("geist"));
    f.families.insert(FontFamily::Name("bold".into()), with("geist-b"));
    ctx.set_fonts(f);
}
pub fn reg(s: f32) -> FontId { FontId::proportional(s) }
pub fn bold(s: f32) -> FontId { FontId::new(s, FontFamily::Name("bold".into())) }
pub fn b(t: impl Into<String>) -> RichText { RichText::new(t).font(bold(14.5)) }
pub fn h2(t: impl Into<String>) -> RichText { RichText::new(t).font(bold(17.0)) }

pub fn card(t: &Theme) -> Frame { Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(16).inner_margin(Margin::same(16)) }
pub fn tile(t: &Theme) -> Frame { Frame::new().fill(t.solid).corner_radius(12).inner_margin(Margin::symmetric(12, 10)) }

fn button(ui: &mut Ui, text: &str, fill: Color32, ink: Color32, enabled: bool, line: Color32, size: Option<Vec2>) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(14.0), ink);
    let size = size.unwrap_or(vec2(g.size().x + 26.0, 34.0));
    let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    let k = if !enabled { 0.45 } else if resp.is_pointer_button_down_on() { 0.8 } else if resp.hovered() { 0.92 } else { 1.0 };
    let line = if resp.has_focus() { ui.visuals().selection.stroke.color } else { line };
    ui.painter().rect(r, CornerRadius::same((size.y / 2.0) as u8), fill.gamma_multiply(k), Stroke::new(if resp.has_focus() { 2.0 } else { 1.0 }, line), StrokeKind::Inside);
    ui.painter().galley_with_override_text_color(r.center() - g.size() / 2.0, g, ink.gamma_multiply(if enabled { 1.0 } else { 0.5 }));
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}
pub fn primary(ui: &mut Ui, t: &Theme, text: &str, on: bool) -> bool { button(ui, text, t.inv, t.on_inv, on, Color32::TRANSPARENT, None).clicked() }
pub fn btn(ui: &mut Ui, t: &Theme, text: &str, on: bool) -> bool { button(ui, text, t.solid, t.ink, on, t.line, None).clicked() }
pub fn icon(ui: &mut Ui, t: &Theme, i: &str, tip: &str) -> Response { button(ui, i, Color32::TRANSPARENT, t.mute, true, Color32::TRANSPARENT, Some(vec2(34.0, 34.0))).on_hover_text(tip) }

/// Linha de botões alinhada à direita, com a altura de um botão.
pub fn actions(ui: &mut Ui, add: impl FnOnce(&mut Ui)) { ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), egui::Layout::right_to_left(egui::Align::Center), add); }

pub fn badge(ui: &mut Ui, t: &Theme, n: i64) { if n > 0 { pill(ui, &n.to_string(), t.inv, t.on_inv); } }
pub fn pill(ui: &mut Ui, text: &str, fill: Color32, ink: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), bold(12.0), ink);
    let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 14.0).max(21.0), 21.0), Sense::hover());
    ui.painter().rect_filled(r, 11, fill);
    ui.painter().galley(r.center() - g.size() / 2.0, g, ink);
    resp
}
pub fn temp(ui: &mut Ui, t: &Theme, v: &str) {
    if v.is_empty() { return; }
    let (f, i) = if v == "quente" { (t.gold, h(0x1a1500)) } else { (t.sunk, t.mute) };
    pill(ui, match v { "quente" => "Quente", "morno" => "Morno", _ => "Frio" }, f, i);
}
/// Abas em pílula. Devolve true se mudou.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, t: &Theme, cur: &mut T, items: &[(T, String)]) -> bool {
    let w = (ui.available_width() / items.len() as f32).floor();
    let (r, _) = ui.allocate_exact_size(vec2(w * items.len() as f32, 38.0), Sense::hover());
    ui.painter().rect_filled(r, 19, t.sunk);
    let mut changed = false;
    for (i, (v, name)) in items.iter().enumerate() {
        let c = Rect::from_min_size(r.min + vec2(w * i as f32, 0.0), vec2(w, 38.0)).shrink(3.0);
        let resp = ui.interact(c, ui.scope_id().with(("aba", i, name.split(' ').next())), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, *v == *cur, name));
        if *v == *cur { ui.painter().rect(c, 16, t.solid, Stroke::new(1.0, t.line), StrokeKind::Inside); }
        if resp.has_focus() { ui.painter().rect_stroke(c, 16, Stroke::new(2.0, t.gold), StrokeKind::Inside); }
        ui.painter().text(c.center(), Align2::CENTER_CENTER, name, bold(13.5), if *v == *cur || resp.hovered() { t.ink } else { t.mute });
        if resp.clicked() && *v != *cur { *cur = *v; changed = true; }
    }
    changed
}
pub fn initials(name: &str) -> String {
    let skip = ["de", "da", "do", "dos", "das", "e", "dr.", "dra."];
    let w: Vec<char> = name.split_whitespace().filter(|w| !skip.contains(&w.to_lowercase().as_str())).filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).collect();
    w.iter().take(2).flat_map(|c| c.to_uppercase()).collect()
}
/// Avatar com anel: dourado enquanto a espera é curta, vermelho quando passou de uma hora.
pub fn paint_avatar(ui: &Ui, t: &Theme, c: Pos2, r: f32, name: &str, waiting: Option<i64>) {
    let p = ui.painter();
    p.circle_filled(c, r, t.solid);
    p.circle_stroke(c, r, match waiting { Some(w) => Stroke::new(2.5, wait_color(t, w)), None => Stroke::new(1.0, t.line) });
    p.text(c, Align2::CENTER_CENTER, initials(name), bold(r * 0.66), if waiting.is_some() { t.ink } else { t.mute });
}
pub fn wait_color(t: &Theme, since: i64) -> Color32 { if now() - since > 3_600_000 { t.alert } else { t.gold } }
pub fn avatar(ui: &mut Ui, t: &Theme, name: &str, r: f32) { let (rect, _) = ui.allocate_exact_size(Vec2::splat(r * 2.0 + 2.0), Sense::hover()); paint_avatar(ui, t, rect.center(), r, name, None); }

pub fn field(ui: &mut Ui, t: &Theme, label: &str, v: &mut String) -> Response { field_hint(ui, t, label, v, "") }
pub fn field_hint(ui: &mut Ui, t: &Theme, label: &str, v: &mut String, hint: &str) -> Response {
    let l = ui.add(egui::Label::new(RichText::new(label).small().color(t.mute)));
    ui.add_space(-4.0);
    let r = ui.add(egui::TextEdit::singleline(v).hint_text(hint.to_string()).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8))).labelled_by(l.id);
    ui.add_space(2.0);
    r
}
pub fn area(ui: &mut Ui, t: &Theme, label: &str, v: &mut String, rows: usize) -> Response {
    let l = ui.add(egui::Label::new(RichText::new(label).small().color(t.mute)));
    ui.add_space(-4.0);
    let r = ui.add(egui::TextEdit::multiline(v).desired_rows(rows).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8))).labelled_by(l.id);
    ui.add_space(2.0);
    r
}
pub fn choose(ui: &mut Ui, t: &Theme, label: &str, v: &mut String, items: &[(&str, &str)]) -> bool {
    ui.label(RichText::new(label).small().color(t.mute));
    ui.add_space(-4.0);
    let old = v.clone();
    let shown = items.iter().find(|i| i.0 == v).map_or("Escolha", |i| i.1);
    egui::ComboBox::from_id_salt(label).selected_text(shown).width(ui.available_width()).height(470.0).show_ui(ui, |ui| for (id, n) in items { ui.selectable_value(v, id.to_string(), *n); });
    ui.add_space(2.0);
    old != *v
}
pub fn number(ui: &mut Ui, label: &str, v: &mut i64, range: std::ops::RangeInclusive<i64>, suffix: &str) {
    ui.horizontal(|ui| { ui.label(label); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.add(egui::DragValue::new(v).range(range).suffix(suffix.to_string()))); });
}
pub fn empty(ui: &mut Ui, t: &Theme, i: &str, text: &str) {
    ui.vertical_centered(|ui| { ui.add_space(40.0); ui.label(RichText::new(i).size(26.0).color(t.mute)); ui.label(RichText::new(text).color(t.mute)); ui.add_space(24.0); });
}
/// Texto em uma linha, cortado com reticências, pintado direto.
pub fn line(ui: &Ui, pos: Pos2, w: f32, text: &str, font: FontId, color: Color32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.replace('\n', " "), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(w.max(8.0));
    let g = ui.painter().layout_job(job);
    let used = g.size().x;
    ui.painter().galley(pos, g, color);
    used
}
pub fn right(ui: &Ui, pos: Pos2, text: &str, font: FontId, color: Color32) -> f32 { ui.painter().text(pos, Align2::RIGHT_TOP, text, font, color).width() }

pub fn at(ms: i64) -> DateTime<Local> { Local.timestamp_millis_opt(ms).single().unwrap_or_else(Local::now) }
pub fn ago(ms: i64) -> String {
    let m = (now() - ms).max(0) / 60_000;
    match m { 0 => "agora".into(), 1..=59 => format!("{m} min"), 60..=1439 => format!("{}h{:02}", m / 60, m % 60), 1440..=2879 => "1 dia".into(), _ => format!("{} dias", m / 1440) }
}
pub fn day(ms: i64) -> String {
    let (d, n) = (at(ms).date_naive(), Local::now().date_naive());
    match (d - n).num_days() { 0 => "Hoje".into(), 1 => "Amanhã".into(), -1 => "Ontem".into(), _ => {
        const W: [&str; 7] = ["seg.", "ter.", "qua.", "qui.", "sex.", "sáb.", "dom."];
        use chrono::Datelike;
        format!("{} {}", W[d.weekday().num_days_from_monday() as usize], d.format(if d.year() == n.year() { "%d/%m" } else { "%d/%m/%Y" })) } }
}
pub fn clock(ms: i64) -> String { at(ms).format("%H:%M").to_string() }
pub fn short(ms: i64) -> String { if at(ms).date_naive() == Local::now().date_naive() { clock(ms) } else { at(ms).format("%d/%m").to_string() } }
pub fn date_text(ms: i64) -> String { at(ms).format("%d/%m/%Y %H:%M").to_string() }
/// Lê "05/01/2027 10:00" (o ano e o horário podem faltar).
pub fn parse_date(s: &str) -> Option<i64> {
    use chrono::{Datelike, NaiveDate};
    let mut p = s.split_whitespace();
    let d: Vec<u32> = p.next()?.split('/').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let hm = p.next().unwrap_or("9:00").replace('h', ":");
    let mut t = hm.split(':');
    let (hh, mm) = (t.next()?.parse().ok()?, t.next().filter(|x| !x.is_empty()).map_or(Some(0), |x| x.parse().ok())?);
    let today = Local::now().date_naive();
    let (dd, mo) = (*d.first()?, *d.get(1)?);
    let y = match d.get(2) { Some(y) if *y < 100 => 2000 + *y as i32, Some(y) => *y as i32, None => { let y = today.year(); if NaiveDate::from_ymd_opt(y, mo, dd)? < today { y + 1 } else { y } } };
    NaiveDate::from_ymd_opt(y, mo, dd)?.and_hms_opt(hh, mm, 0)?.and_local_timezone(Local).earliest().map(|d| d.timestamp_millis())
}
pub fn in_days(d: i64, hour: u32) -> i64 { (Local::now().date_naive() + chrono::Duration::days(d)).and_hms_opt(hour, 0, 0).and_then(|x| x.and_local_timezone(Local).earliest()).map_or_else(now, |d| d.timestamp_millis()) }

/// A marca da Lumen Connection, desenhada em vetor.
pub fn logo(ui: &mut Ui, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = |x: f32, y: f32| r.min + vec2(x, y) * (size / 460.0);
    let paint = ui.painter();
    paint.rect_filled(r, CornerRadius::same((size * 0.226) as u8), Color32::BLACK);
    for q in [[(54., 216.), (216., 42.), (216., 66.), (77., 216.)], [(406., 216.), (244., 42.), (244., 66.), (383., 216.)], [(54., 244.), (216., 418.), (216., 394.), (77., 244.)], [(406., 244.), (244., 418.), (244., 394.), (383., 244.)]] {
        paint.add(egui::Shape::convex_polygon(q.iter().map(|a| p(a.0, a.1)).collect(), Color32::WHITE, Stroke::NONE));
    }
    paint.add(egui::Shape::convex_polygon(vec![p(230., 126.), p(327., 230.), p(230., 334.), p(133., 230.)], h(0xf5c518), Stroke::NONE));
}
pub fn status_icon(t: &Theme, status: &str) -> (&'static str, Color32) {
    match status { "lida" => (icons::CHECK_CHECK, t.read), "entregue" => (icons::CHECK_CHECK, t.mute), "enviada" => (icons::CHECK, t.mute), "falhou" => (icons::TRIANGLE_ALERT, t.alert), _ => (icons::CLOCK, t.mute) }
}
pub fn qr(ui: &mut Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else { return };
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(r, 14, Color32::WHITE);
    let (n, inner) = (code.width(), r.shrink(size * 0.07));
    let s = inner.width() / n as f32;
    for y in 0..n { for x in 0..n { if code[(x, y)] == qrcode::Color::Dark {
        ui.painter().rect_filled(Rect::from_min_size(pos2(inner.min.x + x as f32 * s, inner.min.y + y as f32 * s), Vec2::splat(s + 0.35)), 0, Color32::BLACK);
    } } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn datas() {
        assert_eq!(date_text(parse_date("05/01/2027 10:30").unwrap()), "05/01/2027 10:30");
        assert_eq!(date_text(parse_date("5/1/27 14h").unwrap()), "05/01/2027 14:00");
        assert!(parse_date("31/02/2027").is_none() && parse_date("amanhã").is_none());
        assert_eq!(initials("Clínica da Aurora"), "CA");
    }
}
