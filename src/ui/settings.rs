//! Ajustes: conexão, IA, ritmo de envio, empresa e links de captação.
use super::{chats::encode, *};
use crate::{ai, update};

pub struct State { pub tab: u8, pub form: Settings, ai_key: String, google_key: String, origin: String, search: String }
impl State { pub fn new(s: &Settings) -> Self { Self { tab: 0, form: s.clone(), ai_key: String::new(), google_key: String::new(), origin: "Instagram".into(), search: String::new() } } }

impl App {
    pub fn settings_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        full(ui, &t, |ui| {
            ui.scope(|ui| { ui.set_max_width(620.0); tabs(ui, &t, &mut self.settings.tab, &[(0, "WhatsApp".into()), (1, "Lumen AI".into()), (2, "Ritmo".into()), (3, "Empresa".into()), (4, "Captação".into()), (5, "Sobre".into())]); });
            ui.add_space(8.0);
            scroll("ajustes").show(ui, |ui| { ui.set_max_width(560.0); match self.settings.tab { 0 => self.set_whatsapp(ui), 1 => self.set_ai(ui), 2 => self.set_pace(ui), 3 => self.set_company(ui), 4 => self.set_capture(ui), _ => self.set_about(ui) } });
        });
    }
    fn save_bar(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.add_space(8.0);
        let dirty = self.settings.form != self.data.settings;
        let named = !self.settings.form.company.trim().is_empty();
        if !named { ui.label(RichText::new("O nome da empresa é obrigatório.").small().color(t.alert)); }
        ui.horizontal(|ui| {
            if primary(ui, &t, "Salvar", dirty && named) {
                let f = &mut self.settings.form;
                if f.hour_end <= f.hour_start { f.hour_end = (f.hour_start + 1).min(24); }
                let f = f.clone();
                if self.act(|c| save_settings(c, &f)).is_some() { self.core.toast("Ajustes salvos", false); }
            }
            if dirty && btn(ui, &t, "Desfazer", true) { self.settings.form = self.data.settings.clone(); }
        });
    }
    fn set_whatsapp(&mut self, ui: &mut Ui) {
        let t = self.t;
        let w = self.core.wa.lock().unwrap().clone();
        if let Some(e) = &w.error { ui.label(RichText::new(format!("{}  {e}", icons::TRIANGLE_ALERT)).color(t.alert)); }
        match w.state {
            wa::State::Off => {
                ui.label(h2("Conecte o WhatsApp da empresa"));
                ui.label("As mensagens ficam neste computador. As conversas antigas do celular não são importadas.");
                ui.label(RichText::new("Esta conexão não é oficial da Meta e o número pode ser bloqueado, principalmente se enviar muitos primeiros contatos. Use um número só para a prospecção.").color(t.gold_ink));
                if primary(ui, &t, &format!("{}  Gerar QR code", icons::QR_CODE), true) { wa::connect(&self.core); }
            }
            wa::State::Connecting => { ui.horizontal(|ui| { ui.spinner(); ui.label("Conectando ao WhatsApp"); }); if btn(ui, &t, "Cancelar", true) { wa::shutdown(&self.core); } }
            wa::State::Qr => {
                ui.label(h2("Leia este código com o celular"));
                ui.label("No WhatsApp do celular, abra Aparelhos conectados, toque em Conectar aparelho e aponte a câmera. O código se renova sozinho.");
                if let Some(q) = &w.qr { qr(ui, q, 290.0); }
                if btn(ui, &t, "Cancelar", true) { wa::shutdown(&self.core); }
            }
            wa::State::On => {
                ui.label(h2(if self.core.demo { "Demonstração" } else { "WhatsApp conectado" }));
                if self.core.demo { ui.label("As conversas são fictícias, as respostas são simuladas e nenhuma mensagem sai deste computador. Abra o programa normalmente para usar o WhatsApp de verdade."); }
                else { ui.label(format!("Número {}. O CRM recebe e envia enquanto o programa estiver aberto, inclusive minimizado.", w.me.as_deref().map(crate::rules::show_phone).unwrap_or_default()));
                    if btn(ui, &t, "Desconectar este computador", !self.core.is_busy("sair")) { self.dialog = Some(dialogs::Dialog::Confirm { title: "Desconectar o WhatsApp?".into(), text: "Os leads e as conversas continuam aqui. Para voltar a enviar será preciso ler o QR code de novo.".into(), ok: "Desconectar".into(), id: 0, what: "sair" }); } }
            }
        }
        ui.add_space(14.0);
        ui.label(h2("Seus dados"));
        ui.label(RichText::new(format!("Tudo fica em {}. Copie essa pasta, com o programa fechado, para ter um backup.", self.core.dir.display())).color(t.mute));
        if btn(ui, &t, &format!("{}  Abrir a pasta", icons::FOLDER_OPEN), true) { let _ = open::that_detached(&self.core.dir); }
    }
    fn set_ai(&mut self, ui: &mut Ui) {
        let t = self.t;
        self.set_provider(ui);
        ui.label(h2("Quanto a IA pode fazer sozinha"));
        for (v, n, d) in [("manual", "Só quando eu pedir", "A IA sugere respostas pelo botão na conversa."), ("aprovacao", "Escreve e espera aprovação", "Cada resposta vira um rascunho para você revisar."), ("automatico", "Responde sozinha", "Chama você quando pedem preço, reunião ou uma pessoa.")] {
            ui.radio_value(&mut self.settings.form.autonomy, v.into(), n);
            ui.add_space(-8.0);
            ui.scope(|ui| { ui.spacing_mut().interact_size.y = 16.0; ui.horizontal(|ui| { ui.add_space(18.0); ui.label(RichText::new(d).small().color(t.mute)); }); });
        }
        ui.label(RichText::new("Em qualquer opção, o primeiro contato de uma campanha só sai com a sua aprovação.").small().color(t.mute));
        ui.add_space(6.0);
        area(ui, &t, "Tom de voz", &mut self.settings.form.tone, 2);
        area(ui, &t, "Regras que a IA deve seguir", &mut self.settings.form.rules, 3);
        self.save_bar(ui);
    }
    fn set_provider(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.label(h2("Qual IA usar"));
        if self.core.demo { ui.label(RichText::new("A IA fica desligada na demonstração.").color(t.mute)); ui.add_space(14.0); return; }
        let list: Vec<(&str, &str)> = ai::PROVIDERS.iter().map(|p| (p.id, p.name)).collect();
        if choose(ui, &t, "Provedor", &mut self.settings.form.ai_provider, &list) { self.settings.ai_key.clear(); self.settings.search.clear(); self.apply_ai(); if !ai::provider(&self.settings.form.ai_provider).local() && self.settings.form.ai_provider != "outro" { engine::list_models(&self.core); } }
        let p = ai::provider(&self.settings.form.ai_provider);
        let has_key = self.core.ai_key.load(Ordering::Relaxed);
        if !p.note.is_empty() { ui.label(RichText::new(p.note).small().color(t.mute)); }
        if p.id == "outro" {
            field_hint(ui, &t, "Endereço", &mut self.settings.form.ai_url, "https://exemplo.com/v1");
            if self.settings.form.ai_url != self.data.settings.ai_url && primary(ui, &t, "Usar este endereço", !self.settings.form.ai_url.trim().is_empty()) {
                match ai::check_url(&self.settings.form.ai_url) { Ok(u) => { self.settings.form.ai_url = u; self.apply_ai(); engine::list_models(&self.core); } Err(e) => self.core.toast(e.to_string(), true) }
            }
        }
        if p.needs_key() || p.id == "outro" {
            ui.add_space(4.0);
            ui.label(RichText::new(if has_key { "Chave guardada no Cofre de Credenciais do Windows." } else { "A chave fica no Cofre de Credenciais do Windows. O uso é cobrado na sua conta do provedor." }).small().color(t.mute));
            if !has_key || !self.settings.ai_key.is_empty() { ui.add(egui::TextEdit::singleline(&mut self.settings.ai_key).password(true).hint_text("Cole a chave").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8))); }
            ui.horizontal(|ui| {
                if !has_key && primary(ui, &t, "Guardar chave", !self.settings.ai_key.trim().is_empty()) { self.key(&p.secret(), true); if p.id != "outro" || !self.data.settings.ai_url.is_empty() { engine::list_models(&self.core); } }
                if !has_key && p.needs_key() && btn(ui, &t, "Criar uma chave", true) { let _ = open::that_detached(p.keys); }
                if has_key && btn(ui, &t, "Remover chave", true) { self.settings.ai_key.clear(); self.key(&p.secret(), false); }
            });
        }
        ui.add_space(4.0);
        self.pick_model(ui, p);
        ui.horizontal(|ui| {
            let on = self.core.ai_on();
            let busy = self.core.is_busy("testeia");
            if on && btn(ui, &t, if busy { "Testando" } else { "Testar a IA" }, !busy) { engine::test_ai(&self.core); }
            ui.label(RichText::new(if on { "A IA está ligada." } else { "A IA está desligada. As campanhas usam o texto do modelo, sem IA." }).color(if on { t.ok } else { t.mute }));
        });
        ui.label(RichText::new(if p.local() { "A ficha e a conversa do lead ficam neste computador.".to_string() } else { format!("Para escrever, a IA envia a ficha e a conversa do lead para {}.", if p.id == "outro" { "o endereço acima" } else if p.id == "anthropic" { "a Anthropic" } else { p.short() }) }).small().color(t.mute));
        ui.add_space(14.0);
    }
    fn pick_model(&mut self, ui: &mut Ui, p: &ai::Provider) {
        let t = self.t;
        let now = self.settings.form.ai_model();
        let (of, list) = self.core.models.lock().unwrap().clone();
        ui.label(RichText::new(if now.is_empty() { "Escolha o modelo".to_string() } else { format!("Modelo: {now}") }).font(bold(14.0)));
        let busy = self.core.is_busy("modelos");
        if of != p.id || list.is_empty() {
            if btn(ui, &t, if busy { "Buscando modelos" } else if now.is_empty() { "Ver modelos" } else { "Trocar modelo" }, !busy) { engine::list_models(&self.core); }
            return;
        }
        let q = self.settings.search.trim().to_lowercase();
        if list.len() > 8 { field_hint(ui, &t, &format!("Procurar entre {} modelos", list.len()), &mut self.settings.search, if p.id == "openrouter" { "claude, gpt, gratuito" } else { "Nome do modelo" }); }
        if p.id == "openrouter" { ui.label(RichText::new("Preço por 1 milhão de tokens: entrada / saída.").small().color(t.mute)); }
        let found: Vec<&ai::Model> = list.iter().filter(|m| q.split_whitespace().all(|w| m.id.to_lowercase().contains(w) || m.note.to_lowercase().contains(w))).collect();
        let mut pick = None;
        if found.is_empty() { ui.label(RichText::new("Nenhum modelo com esse nome.").color(t.mute)); }
        egui::ScrollArea::vertical().id_salt("modelos").max_height(218.0).auto_shrink([false, true]).show_rows(ui, 30.0, found.len(), |ui, rows| for m in &found[rows] {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 30.0), Sense::click());
            let on = m.id == now;
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &m.id));
            if on || resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, 8, if on { t.solid } else { t.sunk }); }
            let w = r.width() * 0.62;
            line(ui, r.min + vec2(10.0, 7.0), w - 16.0, &m.id, if on { bold(13.5) } else { reg(13.5) }, t.ink);
            line(ui, r.min + vec2(w, 7.0), r.width() - w - 8.0, &m.note, reg(12.5), if m.note == "Gratuito" { t.ok } else { t.mute });
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { pick = Some(m.id.clone()); }
        });
        if let Some(id) = pick { self.settings.form.ai_models.insert(p.id.into(), id); self.apply_ai(); }
        ui.add_space(4.0);
    }
    /// Provedor e modelo valem na hora, sem mexer nos outros campos ainda não salvos.
    fn apply_ai(&mut self) {
        let f = self.settings.form.clone();
        self.act(|c| { let mut s = settings(c); (s.ai_provider, s.ai_models, s.ai_url) = (f.ai_provider, f.ai_models, if ai::check_url(&f.ai_url).is_ok() { f.ai_url } else { s.ai_url }); save_settings(c, &s) });
        engine::load_keys(&self.core);
        self.core.changed();
    }
    fn key(&mut self, name: &str, saved: bool) {
        let v = if name == "google" { std::mem::take(&mut self.settings.google_key) } else { std::mem::take(&mut self.settings.ai_key) };
        match engine::save_key(&self.core, name, &v) { Ok(()) => self.core.toast(if saved { "Chave guardada" } else { "Chave removida" }, false), Err(e) => self.core.toast(format!("O Windows não guardou a chave: {e}"), true) }
    }
    fn set_pace(&mut self, ui: &mut Ui) {
        let t = self.t;
        let f = &mut self.settings.form;
        ui.label(h2("Primeiros contatos"));
        ui.label(RichText::new("Quem já conversa com você recebe a resposta na hora, sem estes limites.").small().color(t.mute));
        number(ui, "Contatos novos por dia", &mut f.daily_limit, 1..=200, "");
        number(ui, "Intervalo entre envios", &mut f.min_interval_sec, 30..=3600, " segundos");
        let (mut a, mut b) = (f.hour_start as i64, f.hour_end as i64);
        number(ui, "Começa às", &mut a, 0..=23, "h"); number(ui, "Termina às", &mut b, 1..=24, "h");
        (f.hour_start, f.hour_end) = (a as u32, b as u32);
        ui.checkbox(&mut f.weekends, "Enviar também no fim de semana");
        if f.daily_limit > 50 { ui.label(RichText::new("Acima de 50 por dia o risco de bloqueio do número aumenta bastante.").color(t.gold_ink)); }
        ui.add_space(8.0);
        ui.label(h2("Quem não respondeu"));
        number(ui, "Retomar depois de", &mut f.followup_days, 1..=30, " dias");
        number(ui, "Retomadas por lead", &mut f.followup_max, 0..=5, "");
        ui.add_space(8.0);
        ui.label(h2("Metas do mês"));
        number(ui, "Contatos novos", &mut f.goal_contacts, 1..=5000, "");
        number(ui, "Reuniões feitas", &mut f.goal_meetings, 1..=500, "");
        self.save_bar(ui);
    }
    fn set_company(&mut self, ui: &mut Ui) {
        let t = self.t;
        let f = &mut self.settings.form;
        field(ui, &t, "Nome da empresa", &mut f.company);
        field(ui, &t, "Site", &mut f.site);
        area(ui, &t, "O que vocês oferecem", &mut f.offer, 5);
        self.save_bar(ui);
        ui.add_space(14.0);
        ui.label(h2("Busca de empresas"));
        ui.label(RichText::new(if self.core.google.lock().unwrap().is_some() { "Usando o Google Places." } else { "Usando o OpenStreetMap, gratuito, em que poucas empresas têm telefone. Uma chave do Google Places traz mais telefones e pode ter custo." }).small().color(t.mute));
        if self.core.demo { return; }
        ui.add(egui::TextEdit::singleline(&mut self.settings.google_key).password(true).hint_text("Chave do Google Places").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
        ui.horizontal(|ui| {
            if btn(ui, &t, "Guardar chave", !self.settings.google_key.trim().is_empty()) { self.key("google", true); }
            if self.core.google.lock().unwrap().is_some() && btn(ui, &t, "Remover chave", true) { self.settings.google_key.clear(); self.key("google", false); }
        });
    }
    /// Primeiro uso: nada mais aparece até a pessoa dizer em nome de qual empresa vai escrever.
    pub fn setup_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        scroll("primeiro_uso").show(ui, |ui| ui.vertical_centered(|ui| {
            ui.add_space(((ui.ctx().content_rect().height() - 560.0) / 2.0).max(8.0));
            ui.allocate_ui_with_layout(vec2(480.0, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| { logo(ui, 34.0); ui.label(RichText::new("Zap Connection").font(bold(16.5))); });
                ui.add_space(14.0);
                ui.label(RichText::new("Qual é a sua empresa?").font(bold(23.0)));
                ui.label(RichText::new("As mensagens e a IA se apresentam com este nome. Você pode mudar depois em Ajustes.").color(t.mute));
                ui.add_space(8.0);
                let f = &mut self.settings.form;
                let r = field(ui, &t, "Nome da empresa (obrigatório)", &mut f.company);
                if ui.ctx().memory(|m| m.focused().is_none()) && f.company.is_empty() { r.request_focus(); }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                field_hint(ui, &t, "Site", &mut f.site, "Opcional");
                area(ui, &t, "O que vocês oferecem", &mut f.offer, 4);
                ui.label(RichText::new("Opcional. Ajuda a IA a explicar o seu trabalho.").small().color(t.mute));
                ui.add_space(10.0);
                let ok = !f.company.trim().is_empty();
                if (primary(ui, &t, "Começar a usar", ok) || enter) && ok {
                    f.ready = true;
                    f.company = f.company.trim().into();
                    let s = f.clone();
                    if self.act(|c| save_settings(c, &s)).is_some() {
                        self.data.settings = s;
                        engine::start(&self.core);
                        if wa::has_session(&self.core) { wa::connect(&self.core); }
                        self.page = Page::Settings;
                        self.settings.tab = 0;
                    } else { self.settings.form.ready = false; }
                }
            });
        }));
    }
    fn set_about(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.label(h2(concat!("Zap Connection ", env!("CARGO_PKG_VERSION"))));
        if !self.core.demo {
            let state = self.core.update.lock().unwrap().clone();
            let busy = self.core.is_busy("atualizar");
            ui.label(match &state {
                update::State::Downloading(v) => format!("Baixando a versão {v}. Pode continuar trabalhando."),
                update::State::Ready(v) => format!("A versão {v} está pronta e será instalada quando você fechar o programa."),
                update::State::Manual(v) => format!("A versão {v} saiu, mas o programa não pode gravar na própria pasta. Baixe pelo site."),
                update::State::Idle => "As atualizações vêm do GitHub e são conferidas antes de instalar. Seus dados não mudam.".into(),
            });
            if ui.checkbox(&mut self.settings.form.auto_update, "Atualizar automaticamente").changed() {
                let on = self.settings.form.auto_update;
                self.act(|c| { let mut s = settings(c); s.auto_update = on; save_settings(c, &s) });
                if on { update::check(&self.core, true); }
            }
            ui.horizontal(|ui| {
                match state {
                    update::State::Ready(_) => if primary(ui, &t, "Reabrir atualizado", true) { self.apply_update(ui.ctx(), true); },
                    update::State::Manual(_) => if primary(ui, &t, "Baixar", true) { self.apply_update(ui.ctx(), false); },
                    _ => if btn(ui, &t, if busy { "Procurando" } else { "Procurar atualização" }, !busy) { update::check(&self.core, false); },
                }
                if btn(ui, &t, "Ver novidades", true) { let _ = open::that_detached(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases")); }
            });
            ui.add_space(10.0);
        }
        ui.label("© 2026 Lumen Connection. CRM gratuito e de código aberto.");
        ui.label("Você pode usar, estudar, modificar e distribuir este programa sob a licença AGPL-3.0. Quem distribui uma versão modificada, ou a oferece pela internet, precisa liberar o código dela sob a mesma licença.");
        ui.label("O programa é fornecido sem nenhuma garantia. Não tem vínculo com o WhatsApp nem com a Meta.");
        ui.horizontal(|ui| {
            if primary(ui, &t, "Ver o código", true) { let _ = open::that_detached(env!("CARGO_PKG_REPOSITORY")); }
            if btn(ui, &t, "Ler a licença", true) { let _ = open::that_detached(concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/LICENSE")); }
        });
    }
    fn set_capture(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.label(h2("Link para receber contatos"));
        ui.label("Coloque um link diferente em cada lugar: bio do Instagram, site, cartão, anúncio. Quando a pessoa escrever, o lead já entra com a origem certa.");
        field_hint(ui, &t, "Onde o link vai ficar", &mut self.settings.origin, "Instagram");
        let me = self.core.wa.lock().unwrap().me.clone();
        let o: String = self.settings.origin.trim().chars().take(40).collect();
        match me.filter(|_| !self.core.demo) {
            None => { ui.label(RichText::new("Conecte o WhatsApp para gerar o link.").color(t.mute)); }
            Some(me) if !o.is_empty() => {
                let link = format!("https://wa.me/{me}?text={}", encode(&format!("Olá! Vim pelo {o} e quero saber mais.")));
                tile(&t).show(ui, |ui| ui.add(egui::Label::new(RichText::new(&link).small()).wrap().selectable(true)));
                if primary(ui, &t, &format!("{}  Copiar link", icons::COPY), true) { ui.ctx().copy_text(link.clone()); self.core.toast("Link copiado", false); }
                ui.add_space(6.0);
                qr(ui, &link, 200.0);
            }
            _ => {}
        }
    }
}
