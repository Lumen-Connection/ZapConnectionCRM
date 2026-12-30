//! Janelas de criação e confirmação.
use super::*;
use crate::{rules::*, search::{SEGMENTS, UFS}};
use rusqlite::params;

pub enum Dialog {
    Lead(NewLead, String, String), Campaign(Campaign, bool),
    Meeting { id: Option<i64>, lead: i64, title: String, when: String, minutes: i64, place: String },
    Followup { lead: i64, note: String, when: String }, Lost { id: i64, reason: String },
    Confirm { title: String, text: String, ok: String, id: i64, what: &'static str },
}
impl Dialog {
    pub fn lead() -> Self { Self::Lead(NewLead { source: "manual".into(), ..Default::default() }, String::new(), String::new()) }
    pub fn meeting(lead: i64) -> Self { Self::Meeting { id: None, lead, title: "Conversa com a Lumen".into(), when: date_text(in_days(1, 10)), minutes: 30, place: String::new() } }
    pub fn followup(lead: i64) -> Self { Self::Followup { lead, note: String::new(), when: date_text(in_days(2, 9)) } }
    pub fn campaign(s: &Settings) -> Self { Self::Campaign(Campaign { city: "João Pessoa".into(), uf: "PB".into(), segment: "saude".into(), quantity: 50, signal: "sem_site".into(),
        template: format!("Olá! Aqui é da {}. Encontrei a {{empresa}} em {{cidade}} e gostaria de apresentar o nosso trabalho. Faz sentido conversarmos? Se preferir não receber mensagens, é só avisar.", s.company), ..Default::default() }, true) }
}
impl App {
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let t = self.t;
        let mut keep = true;
        let m = egui::Modal::new(egui::Id::unique("janela")).frame(Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(18).inner_margin(Margin::same(20))).show(ctx, |ui| {
            ui.set_width(if matches!(d, Dialog::Campaign(..)) { 520.0 } else { 400.0 });
            match &mut d {
                Dialog::Lead(n, phone, city) => {
                    ui.label(h2("Novo lead"));
                    { let r = field_hint(ui, &t, "Empresa ou pessoa", &mut n.name, "Obrigatório"); first(ui, r); }
                    field_hint(ui, &t, "WhatsApp com DDD", phone, "(83) 99999-0000");
                    field(ui, &t, "Pessoa de contato", &mut n.contact_name);
                    field(ui, &t, "Cidade", city);
                    if self.buttons(ui, "Criar lead", !n.name.trim().is_empty(), &mut keep) {
                        n.phone = normalize_phone(phone); n.city = city.trim().into();
                        if n.phone.is_none() && !phone.trim().is_empty() { self.core.toast("Telefone inválido. Use DDD e número.", true); return; }
                        let found = n.phone.as_deref().and_then(|p| find_by_phone(&self.core.db(), p).ok().flatten());
                        if let Some(l) = found { self.core.toast(format!("Este telefone já é de {}", l.name), true); if l.list_status != "ignorado" { self.open(l.id); } keep = false; return; }
                        let new = n.clone();
                        if let Some(Some(id)) = self.act(|c| create_lead(c, &new)) { keep = false; self.data = Data::load(&self.core, Some(id), self.page).unwrap_or_default(); self.open(id); }
                    }
                }
                Dialog::Campaign(c, new) => {
                    ui.label(h2(if *new { "Nova campanha" } else { "Editar campanha" }));
                    ui.spacing_mut().item_spacing.y = 6.0;
                    { let r = field_hint(ui, &t, "Nome", &mut c.name, "Clínicas de João Pessoa"); first(ui, r); }
                    let segs: Vec<(&str, &str)> = SEGMENTS.iter().map(|s| (s.0, s.1)).collect();
                    choose(ui, &t, "Segmento", &mut c.segment, &segs);
                    ui.columns(2, |u| { field(&mut u[0], &t, "Cidade", &mut c.city); let ufs: Vec<(&str, &str)> = UFS.iter().map(|u| (*u, *u)).collect(); choose(&mut u[1], &t, "Estado", &mut c.uf, &ufs); });
                    choose(ui, &t, "Dar prioridade a", &mut c.signal, &[("sem_site", "Empresas sem site"), ("com_site", "Empresas que já têm site"), ("neutro", "Tanto faz")]);
                    field_hint(ui, &t, "Cliente ideal", &mut c.icp, "Clínicas pequenas que agendam por telefone");
                    area(ui, &t, "Modelo da primeira mensagem. Use {empresa}, {contato} e {cidade}", &mut c.template, 4);
                    number(ui, "Empresas por busca", &mut c.quantity, 5..=200, "");
                    let ok = !c.name.trim().is_empty() && !c.city.trim().is_empty();
                    if self.buttons(ui, if *new { "Criar e buscar" } else { "Salvar" }, ok, &mut keep) {
                        let c = c.clone();
                        let r = if *new { self.act(|k| { k.execute("INSERT INTO campaigns(name,segment,city,uf,quantity,icp,signal,template,created_at) VALUES(?,?,?,?,?,?,?,?,?)", params![c.name.trim(), c.segment, c.city.trim(), c.uf, c.quantity, c.icp, c.signal, c.template, now()])?; Ok(k.last_insert_rowid()) }) }
                            else { self.act(|k| { k.execute("UPDATE campaigns SET name=?,segment=?,city=?,uf=?,quantity=?,icp=?,signal=?,template=? WHERE id=?", params![c.name.trim(), c.segment, c.city.trim(), c.uf, c.quantity, c.icp, c.signal, c.template, c.id])?; Ok(c.id) }) };
                        if let Some(id) = r { keep = false; self.campaign = Some(id); if *new { self.page = Page::Campaigns; engine::find_companies(&self.core, id); } }
                    }
                }
                Dialog::Meeting { id, lead, title, when, minutes, place } => {
                    ui.label(h2(if id.is_some() { "Remarcar reunião" } else { "Marcar reunião" }));
                    field(ui, &t, "Assunto", title);
                    let w = self.when(ui, when, &[("Amanhã 10h", 1, 10), ("Amanhã 15h", 1, 15), ("Em 7 dias", 7, 10)]);
                    number(ui, "Duração", minutes, 10..=480, " min");
                    field_hint(ui, &t, "Local ou link", place, "Google Meet, endereço");
                    if self.buttons(ui, "Salvar reunião", w.is_some() && !title.trim().is_empty(), &mut keep) && let Some(w) = w {
                        let (id, lead, title, m, place) = (*id, *lead, title.trim().to_string(), *minutes, place.trim().to_string());
                        if self.act(|c| {
                            match id { Some(id) => { c.execute("UPDATE meetings SET starts_at=?,minutes=?,title=?,place=? WHERE id=?", params![w, m, title, place, id])?; }
                                None => { c.execute("INSERT INTO meetings(lead_id,starts_at,minutes,title,place,created_at) VALUES(?,?,?,?,?,?)", params![lead, w, m, title, place, now()])?; advance(c, lead, "reuniao")?; } }
                            log(c, "reuniao", &format!("Reunião: {}", date_text(w)), Some(lead))
                        }).is_some() { keep = false; self.core.toast("Reunião na agenda", false); }
                    }
                }
                Dialog::Followup { lead, note, when } => {
                    ui.label(h2("Agendar retorno"));
                    { let r = field_hint(ui, &t, "O que fazer", note, "Confirmar o orçamento"); first(ui, r); }
                    let w = self.when(ui, when, &[("Hoje 17h", 0, 17), ("Amanhã 9h", 1, 9), ("Em 7 dias", 7, 9)]);
                    if self.buttons(ui, "Agendar", w.is_some() && !note.trim().is_empty(), &mut keep) && let Some(w) = w {
                        let (l, n) = (*lead, note.trim().to_string());
                        if self.act(|c| { c.execute("INSERT INTO followups(lead_id,due_at,note,created_at) VALUES(?,?,?,?)", params![l, w, n, now()])?; Ok(()) }).is_some() { keep = false; self.core.toast("Retorno agendado", false); }
                    }
                }
                Dialog::Lost { id, reason } => {
                    ui.label(h2("Por que perdemos?"));
                    ui.horizontal_wrapped(|ui| for r in ["Sem orçamento", "Não respondeu", "Escolheu outro", "Não é o momento", "Sem necessidade"] { if btn(ui, &t, r, true) { *reason = r.into(); } });
                    field(ui, &t, "Motivo", reason);
                    if self.buttons(ui, "Marcar como perdido", !reason.trim().is_empty(), &mut keep) { let (id, r) = (*id, reason.trim().to_string()); if self.act(|c| set_stage(c, id, "perdido", &r)).is_some() { keep = false; } }
                }
                Dialog::Confirm { title, text, ok, id, what } => {
                    ui.label(h2(title.as_str()));
                    ui.label(text.as_str());
                    if self.buttons(ui, ok, true, &mut keep) {
                        keep = false;
                        let id = *id;
                        match *what {
                            "sair" => wa::logout(&self.core),
                            "ignorar" => { self.act(|c| { drop_drafts(c, id)?; c.execute("DELETE FROM messages WHERE lead_id=? AND status='fila'", [id])?; c.execute("UPDATE leads SET list_status='ignorado', waiting_since=NULL WHERE id=?", [id])?; Ok(()) }); }
                            _ => {
                                let files: Vec<String> = self.data.msgs.iter().filter(|m| m.lead_id == id).filter_map(|m| m.media.clone()).collect();
                                if self.act(|c| { c.execute("DELETE FROM leads WHERE id=?", [id])?; Ok(()) }).is_some() { for f in files { let _ = std::fs::remove_file(self.core.media(&f)); } }
                            }
                        }
                    }
                }
            }
        });
        if keep && !m.should_close() { self.dialog = Some(d); }
    }
    /// Campo de data com atalhos. Devolve o horário se for válido.
    fn when(&self, ui: &mut Ui, v: &mut String, quick: &[(&str, i64, u32)]) -> Option<i64> {
        let t = self.t;
        field_hint(ui, &t, "Dia e hora", v, "05/01/2027 10:00");
        ui.horizontal(|ui| for (n, d, h) in quick { if btn(ui, &t, n, true) { *v = date_text(in_days(*d, *h)); } });
        let w = parse_date(v);
        if w.is_none() { ui.label(RichText::new("Escreva como 05/01/2027 10:00").small().color(t.alert)); }
        w
    }
    fn buttons(&self, ui: &mut Ui, ok: &str, on: bool, keep: &mut bool) -> bool {
        let t = self.t;
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), Layout::right_to_left(Align::Center), |ui| { let r = primary(ui, &t, ok, on); if btn(ui, &t, "Cancelar", true) { *keep = false; } r }).inner
    }
}
/// Ao abrir a janela, o cursor já começa no primeiro campo.
fn first(ui: &Ui, r: egui::Response) { if ui.ctx().memory(|m| m.focused().is_none()) { r.request_focus(); } }
