//! Ajustes: conexão, IA, ritmo de envio, empresa e links de captação.
use super::{chats::encode, *};

pub struct State { pub tab: u8, pub form: Settings, ai_key: String, google_key: String, origin: String }
impl State { pub fn new(s: &Settings) -> Self { Self { tab: 0, form: s.clone(), ai_key: String::new(), google_key: String::new(), origin: "Instagram".into() } } }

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
        ui.horizontal(|ui| {
            if primary(ui, &t, "Salvar", dirty) {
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
        ui.add_space(14.0);
        ui.label(h2("Chave da IA"));
        if self.core.demo { ui.label(RichText::new("A IA fica desligada na demonstração.").color(t.mute)); return; }
        ui.label(if self.core.ai_on() { "A IA está ligada." } else { "A IA está desligada. As campanhas usam o texto do modelo, sem IA." });
        ui.label(RichText::new("Crie a chave em platform.claude.com. O uso é cobrado na sua conta da Anthropic, que guarda as conversas por 30 dias. A chave fica no Cofre de Credenciais do Windows.").small().color(t.mute));
        ui.add(egui::TextEdit::singleline(&mut self.settings.ai_key).password(true).hint_text("Cole a chave").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
        ui.horizontal(|ui| {
            if primary(ui, &t, "Guardar chave", !self.settings.ai_key.trim().is_empty()) { self.key("anthropic", true); }
            if self.core.ai_on() && btn(ui, &t, "Remover chave", true) { self.settings.ai_key.clear(); self.key("anthropic", false); }
        });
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
    fn set_about(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.label(h2(concat!("Zap Connection ", env!("CARGO_PKG_VERSION"))));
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
