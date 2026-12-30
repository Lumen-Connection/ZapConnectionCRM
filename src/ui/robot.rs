//! Só em desenvolvimento: `--roteiro arquivo` controla a tela e salva imagens, para revisar o visual sem usar o mouse.
//! Uma ação por linha: `click x y`, `dir x y` (botão direito), `drag x y x y`, `text ...`, `key Enter`, `ctrl N`, `wait ms`, `size l a`, `shot nome`, `fim`.
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, ViewportCommand, pos2};
use std::{collections::VecDeque, path::PathBuf, time::{Duration, Instant}};

pub struct Robot { steps: VecDeque<String>, queue: VecDeque<Event>, until: Instant, dir: PathBuf }
impl Robot {
    pub fn from_args() -> Option<Self> {
        let a: Vec<String> = std::env::args().collect();
        let f = PathBuf::from(a.get(a.iter().position(|x| x == "--roteiro")? + 1)?);
        let steps = std::fs::read_to_string(&f).ok()?.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect();
        Some(Self { steps, queue: VecDeque::new(), until: Instant::now() + Duration::from_millis(1500), dir: f.parent()?.into() })
    }
    pub fn step(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        ctx.request_repaint_after(Duration::from_millis(16));
        raw.focused = true;
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone));
        if let Some(e) = self.queue.pop_front() { if let Event::Key { modifiers, .. } = &e { raw.events.push(Event::ModifiersChanged(*modifiers)); } raw.events.push(e); return; }
        if Instant::now() < self.until { return; }
        let Some(s) = self.steps.pop_front() else { return };
        let (cmd, rest) = s.split_once(' ').unwrap_or((&s, ""));
        let n: Vec<f32> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        let press = |p: Pos2, b, pressed| Event::PointerButton { pos: p, button: b, pressed, modifiers: Modifiers::NONE };
        let mut wait = 250;
        match cmd {
            "click" | "dir" => { let (p, b) = (pos2(n[0], n[1]), if cmd == "dir" { PointerButton::Secondary } else { PointerButton::Primary }); self.queue.extend([Event::PointerMoved(p), Event::PointerMoved(p), press(p, b, true), press(p, b, false)]); }
            "drag" => { let (a, b) = (pos2(n[0], n[1]), pos2(n[2], n[3])); self.queue.extend([Event::PointerMoved(a), press(a, PointerButton::Primary, true)]); for i in 1..=8 { self.queue.push_back(Event::PointerMoved(a + (b - a) * (i as f32 / 8.0))); } self.queue.push_back(press(b, PointerButton::Primary, false)); }
            "text" => self.queue.push_back(Event::Text(rest.into())),
            "key" | "ctrl" => if let Some(k) = Key::from_name(rest) { let m = if cmd == "ctrl" { Modifiers::CTRL | Modifiers::COMMAND } else { Modifiers::NONE }; for pressed in [true, false] { self.queue.push_back(Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: m }); } },
            "wait" => wait = n[0] as u64,
            "size" => ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(n[0], n[1]))),
            "shot" => {
                let file = self.dir.join(format!("{rest}.png"));
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |i| { let _ = image::save_buffer(file, i.as_raw(), i.width() as u32, i.height() as u32, image::ColorType::Rgba8); })));
            }
            "fim" => ctx.send_viewport_cmd(ViewportCommand::Close),
            _ => {}
        }
        self.until = Instant::now() + Duration::from_millis(wait);
    }
}
