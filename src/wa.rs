//! WhatsApp: conexão por QR code, recebimento e envio. No modo de demonstração nada sai do computador.
use crate::{crm::*, db::*, engine::{Core, Shared, inbound}, rules::phone_key};
use rusqlite::params;
use std::{path::Path, sync::Arc, time::Duration};
use whatsapp_rust::{Jid, SendOptions, SendRequest, bot::EventDelivery, download::DownloadLimits, media, prelude::{Bot, Client, Event, EventKind, InboundMessage, SqliteStore},
    proto_helpers::MessageExt, types::presence::ReceiptType, upload::UploadOptions, waproto::whatsapp as proto};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Off, Connecting, Qr, On }
#[derive(Clone, Debug)]
pub struct Info { pub state: State, pub qr: Option<String>, pub me: Option<String>, pub error: Option<String> }
impl Info { pub fn new(demo: bool) -> Self { Self { state: if demo { State::On } else { State::Off }, qr: None, me: demo.then(|| "Simulador".into()), error: None } } }
pub struct Link { pub client: Arc<Client>, stop: Arc<tokio::sync::Notify> }
pub struct SendFail { pub text: String, pub retry: bool }
fn fail(text: impl Into<String>) -> SendFail { SendFail { text: text.into(), retry: false } }
impl From<anyhow::Error> for SendFail { fn from(e: anyhow::Error) -> Self { fail(e.to_string()) } }
impl From<rusqlite::Error> for SendFail { fn from(e: rusqlite::Error) -> Self { fail(e.to_string()) } }

const MAX_MEDIA: u64 = 60 << 20;
fn set(core: &Core, f: impl FnOnce(&mut Info)) { f(&mut core.wa.lock().unwrap()); core.changed(); }
fn session(core: &Core) -> std::path::PathBuf { core.dir.join("whatsapp.db") }
/// Já houve um pareamento concluído aqui: ao abrir, reconecta sozinho.
pub fn has_session(core: &Core) -> bool { session(core).exists() && core.dir.join("whatsapp.ok").exists() && !core.dir.join("whatsapp.sair").exists() }
/// Apaga a sessão encerrada. Se o arquivo ainda estiver em uso, a marca faz a próxima conexão apagá-lo.
fn forget(core: &Core) {
    let mark = core.dir.join("whatsapp.sair");
    let _ = std::fs::write(&mark, "");
    let gone = ["whatsapp.ok", "whatsapp.db", "whatsapp.db-wal", "whatsapp.db-shm"].iter().all(|f| { let p = core.dir.join(f); !p.exists() || std::fs::remove_file(p).is_ok() });
    if gone { let _ = std::fs::remove_file(mark); }
}

pub fn connect(core: &Shared) {
    if core.demo { return; }
    { let mut w = core.wa.lock().unwrap(); if w.state != State::Off { return; } *w = Info { state: State::Connecting, qr: None, me: None, error: None }; }
    core.changed();
    let me = core.clone();
    core.rt.spawn(async move {
        if let Err(e) = run(&me).await { set(&me, |w| w.error = Some(format!("Não foi possível conectar: {e}"))); }
        *me.link.lock().unwrap() = None;
        set(&me, |w| { w.state = State::Off; w.qr = None; });
    });
}
async fn run(core: &Shared) -> Res<()> {
    if core.dir.join("whatsapp.sair").exists() { forget(core); }
    let store = SqliteStore::open(session(core).to_string_lossy().as_ref()).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    let me = core.clone();
    let stop = Arc::new(tokio::sync::Notify::new());
    let halt = stop.clone();
    let bot = Bot::builder().with_backend(store)
        // Só conversas novas entram no CRM: o histórico pessoal do aparelho não é importado.
        .skip_history_sync().with_event_delivery(EventDelivery::Ordered { capacity: 4096 })
        .on_event_for(&[EventKind::Connected, EventKind::Disconnected, EventKind::LoggedOut, EventKind::PairingQrCode, EventKind::PairingQrCodesExhausted, EventKind::PairError,
            EventKind::StreamReplaced, EventKind::TemporaryBan, EventKind::ClientOutdated, EventKind::Messages, EventKind::Receipt, EventKind::ServerAck], move |e, client| {
            let (me, halt) = (me.clone(), halt.clone());
            async move { if let Err(x) = on_event(&me, &client, &e, &halt).await { me.toast(format!("Falha ao registrar mensagem: {x}"), true); } }
        }).build().await.map_err(|e| anyhow::anyhow!("{e}"))?;
    let client = bot.client();
    *core.link.lock().unwrap() = Some(Link { client: client.clone(), stop: stop.clone() });
    let mut handle = bot.spawn();
    let ended = tokio::select! { _ = &mut handle => true, _ = stop.notified() => false };
    if !ended { let _ = tokio::time::timeout(Duration::from_secs(8), handle.shutdown()).await; }
    drop(client);
    *core.link.lock().unwrap() = None;
    if core.dir.join("whatsapp.sair").exists() { tokio::time::sleep(Duration::from_millis(400)).await; forget(core); }
    Ok(())
}
async fn on_event(core: &Shared, client: &Arc<Client>, e: &Event, stop: &tokio::sync::Notify) -> Res<()> {
    let end = |text: &str| { set(core, |w| w.error = Some(text.into())); stop.notify_one(); };
    match e {
        Event::PairingQrCode(q) => set(core, |w| { w.state = State::Qr; w.qr = Some(q.code.clone()); }),
        Event::PairingQrCodesExhausted(_) => end("O QR code expirou. Gere outro para conectar."),
        Event::PairError(_) => end("O celular não concluiu a conexão. Tente de novo."),
        Event::Connected(_) => {
            let me = client.pn().map(|j| j.user.to_string());
            std::fs::write(core.dir.join("whatsapp.ok"), "")?;
            set(core, |w| *w = Info { state: State::On, qr: None, me, error: None });
            log(&core.db(), "whatsapp", "Conectado", None)?;
        }
        Event::Disconnected(_) => set(core, |w| if w.state == State::On { w.state = State::Connecting }),
        Event::LoggedOut(_) => { let _ = std::fs::write(core.dir.join("whatsapp.sair"), ""); end("O aparelho encerrou a sessão. Conecte de novo pelo QR code."); }
        Event::StreamReplaced(_) => end("Esta sessão foi aberta em outro lugar. Mantenha só um computador conectado."),
        Event::TemporaryBan(b) => end(&format!("O WhatsApp restringiu este número por {} horas. Pare os envios de prospecção.", b.expire.as_secs().div_ceil(3600))),
        Event::ClientOutdated(_) => end("O WhatsApp exige uma versão mais nova do Zap Connection."),
        Event::Messages(batch) => for m in batch.iter() { receive(core, client, m).await?; },
        Event::Receipt(r) => {
            let st = match r.r#type { ReceiptType::Delivered => "entregue", ReceiptType::Read | ReceiptType::Played => "lida", _ => return Ok(()) };
            if r.source.is_group { return Ok(()); }
            { let c = core.db(); for id in &r.message_ids { set_status(&c, id.as_ref(), st)?; } }
            core.changed();
        }
        Event::ServerAck(a) if a.error.is_some() && a.class.as_deref() == Some("message") => { set_status(&core.db(), &a.id, "falhou")?; core.changed(); }
        _ => {}
    }
    Ok(())
}
fn is_chat(j: &Jid) -> bool { j.is_pn() || j.is_lid() }
async fn phone_of(client: &Client, chat: &Jid, alt: Option<&Jid>) -> Option<String> {
    if let Some(j) = [Some(chat), alt].into_iter().flatten().find(|j| j.is_pn()) { return Some(j.user.to_string()); }
    client.get_lid_pn_entry(chat).await.ok().flatten().map(|e| e.phone_number.to_string())
}

pub struct Content { pub kind: &'static str, pub body: String, pub mime: Option<String>, pub filename: Option<String>, pub quoted: Option<String> }
/// Extrai o que interessa ao CRM de uma mensagem do WhatsApp.
pub fn content(m: &proto::Message) -> Option<Content> {
    let b = m.get_base_message();
    let mut o = Content { kind: "text", body: m.text_content().or_else(|| m.get_caption()).unwrap_or("").to_string(), mime: None, filename: None, quoted: None };
    let mut take = |kind, mime: &Option<String>, quoted: Option<&proto::ContextInfo>| { o.kind = kind; o.mime = mime.clone(); o.quoted = quoted.and_then(|q| q.stanza_id.clone()); };
    if let Some(x) = b.image_message.as_option() { take("image", &x.mimetype, x.context_info.as_option()) }
    else if let Some(x) = b.video_message.as_option() { take("video", &x.mimetype, x.context_info.as_option()) }
    else if let Some(x) = b.audio_message.as_option() { take("audio", &x.mimetype, x.context_info.as_option()) }
    else if let Some(x) = b.sticker_message.as_option() { take("sticker", &x.mimetype, x.context_info.as_option()) }
    else if let Some(x) = b.document_message.as_option() { take("document", &x.mimetype, x.context_info.as_option()); o.filename = x.file_name.clone(); }
    else if let Some(x) = b.extended_text_message.as_option() { take("text", &None, x.context_info.as_option()) }
    if o.kind == "text" && o.body.is_empty() {
        if let Some(l) = b.location_message.as_option() { o.body = format!("Localização: https://maps.google.com/?q={},{}", l.degrees_latitude.unwrap_or(0.0), l.degrees_longitude.unwrap_or(0.0)); }
        else if let Some(k) = b.contact_message.as_option() { o.body = format!("Contato: {}", k.display_name.as_deref().unwrap_or("")); }
        else { return None; }
    }
    Some(o)
}
async fn receive(core: &Shared, client: &Arc<Client>, m: &InboundMessage) -> Res<()> {
    let s = &m.info.source;
    let chat = s.chat.to_non_ad();
    if s.is_group || !is_chat(&chat) { return Ok(()); }
    if let Some(r) = m.message.get_base_message().reaction_message.as_option() {
        let target = r.key.as_option().and_then(|k| k.id.clone()).unwrap_or_default();
        core.db().execute("UPDATE messages SET reaction=? WHERE wa_id=?", params![r.text.clone().filter(|t| !t.is_empty()), target])?;
        core.changed();
        return Ok(());
    }
    let Some(k) = content(&m.message) else { return Ok(()) };
    let phone = phone_of(client, &chat, if s.is_from_me { s.recipient_alt.as_ref() } else { s.sender_alt.as_ref() }).await;
    let own = client.pn().map(|j| phone_key(&j.user));
    if own.is_some() && own == phone.as_deref().map(phone_key) { return Ok(()); }
    let at = m.info.timestamp.as_millis().min(now());
    let (id, fresh) = {
        let c = core.db();
        let jid = chat.to_string();
        let known: Option<String> = val(&c, "SELECT list_status FROM leads WHERE jid=?1 OR phone_key=?2", params![jid, phone.as_deref().map(phone_key)])?;
        if known.as_deref() == Some("ignorado") { return Ok(()); }
        let l = lead_for_chat(&c, &jid, phone.as_deref(), if s.is_from_me { "" } else { &m.info.push_name }, &k.body)?;
        let fresh = record(&c, l.id, &Inbound { wa_id: m.info.id.to_string(), me: s.is_from_me, kind: k.kind.into(), body: k.body, media: None, mime: k.mime.clone(), filename: k.filename, quoted: k.quoted, at })?;
        (l.id, fresh)
    };
    if !fresh { return Ok(()); }
    core.changed();
    if k.kind != "text" { fetch_media(core, client, m, k.mime.unwrap_or_default()); }
    if !s.is_from_me && now() - at < 600_000 { inbound(core, id); }
    Ok(())
}
/// Extensões que o CRM abre com um clique. Qualquer outro tipo vira .bin e só é mostrado na pasta.
pub fn extension(mime: &str) -> &'static str {
    match mime.split(';').next().unwrap_or("").trim() {
        "image/jpeg" => "jpg", "image/png" => "png", "image/webp" => "webp", "video/mp4" => "mp4", "audio/ogg" => "ogg", "audio/mpeg" => "mp3", "audio/mp4" => "m4a",
        "application/pdf" => "pdf", "text/plain" => "txt", "text/csv" => "csv",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx", _ => "bin",
    }
}
pub fn mime_of(path: &Path) -> (&'static str, &'static str) {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "jpg" | "jpeg" => ("image", "image/jpeg"), "png" => ("image", "image/png"), "mp4" => ("video", "video/mp4"),
        "ogg" => ("audio", "audio/ogg; codecs=opus"), "mp3" => ("audio", "audio/mpeg"), "m4a" => ("audio", "audio/mp4"), "pdf" => ("document", "application/pdf"),
        "txt" => ("document", "text/plain"), "csv" => ("document", "text/csv"),
        "docx" => ("document", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"), "xlsx" => ("document", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "pptx" => ("document", "application/vnd.openxmlformats-officedocument.presentationml.presentation"), _ => ("document", "application/octet-stream"),
    }
}
pub fn save_file(core: &Core, data: &[u8], ext: &str) -> Res<String> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    std::fs::create_dir_all(core.dir.join("midia"))?;
    let name = format!("{}-{}.{ext}", now(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    std::fs::write(core.media(&name), data)?;
    Ok(name)
}
fn fetch_media(core: &Shared, client: &Arc<Client>, m: &InboundMessage, mime: String) {
    let (core, client, msg, wa_id) = (core.clone(), client.clone(), m.message.clone(), m.info.id.to_string());
    let rt = core.rt.clone();
    rt.spawn(async move {
        let limits = DownloadLimits::new(MAX_MEDIA, MAX_MEDIA);
        let b = msg.get_base_message();
        let data = if let Some(x) = b.image_message.as_option() { client.download(x, limits).await }
            else if let Some(x) = b.video_message.as_option() { client.download(x, limits).await }
            else if let Some(x) = b.audio_message.as_option() { client.download(x, limits).await }
            else if let Some(x) = b.sticker_message.as_option() { client.download(x, limits).await }
            else if let Some(x) = b.document_message.as_option() { client.download(x, limits).await } else { return };
        // Mídia expirada ou grande demais: a mensagem fica registrada sem o arquivo.
        let Ok(data) = data else { return };
        if let Ok(f) = save_file(&core, &data, extension(&mime)) { let _ = core.db().execute("UPDATE messages SET media=? WHERE wa_id=?", params![f, wa_id]); core.changed(); }
    });
}

pub async fn send(core: &Shared, m: &Msg, l: &Lead) -> Result<(), SendFail> {
    if core.demo { return simulate(core, m, l); }
    let client = core.link.lock().unwrap().as_ref().map(|k| k.client.clone()).ok_or(SendFail { text: "WhatsApp desconectado".into(), retry: true })?;
    let jid: Jid = match &l.jid {
        Some(j) => j.parse().map_err(|_| fail("O endereço desta conversa é inválido."))?,
        None => {
            let phone = l.phone.clone().ok_or_else(|| fail("Este lead não tem telefone."))?;
            let found = client.contacts().is_on_whatsapp(&[Jid::pn(phone.as_str())]).await.map_err(|_| SendFail { text: "O WhatsApp não respondeu à consulta do número.".into(), retry: true })?;
            let hit = found.into_iter().find(|f| f.is_registered).ok_or_else(|| fail("Este número não tem WhatsApp."))?;
            let j = hit.lid.unwrap_or(hit.jid).to_non_ad();
            if core.db().execute("UPDATE OR IGNORE leads SET jid=? WHERE id=?", params![j.to_string(), l.id])? == 0 { return Err(fail("Este número já pertence a outro lead.")); }
            j
        }
    };
    let quoted = match m.quoted_id { Some(q) => one::<Msg>(&core.db(), "SELECT * FROM messages WHERE id=?", [q])?, None => None };
    let quote = quoted.and_then(|q| q.wa_id.clone().map(|id| {
        let mut c = proto::ContextInfo::default();
        c.stanza_id = Some(id);
        c.participant = Some(if q.dir == "out" { client.lid().or(client.pn()).map(|j| j.to_non_ad_string()).unwrap_or_default() } else { jid.to_non_ad_string() });
        let mut inner = proto::Message::default();
        inner.conversation = Some(if q.body.is_empty() { " ".into() } else { q.body.clone() });
        c.quoted_message = whatsapp_rust::protobuf::MessageField::some(inner);
        Box::new(c)
    }));
    let message = match &m.media {
        None => {
            let mut p = proto::Message::default();
            match quote {
                None => p.conversation = Some(m.body.clone()),
                Some(q) => { let mut t = proto::message::ExtendedTextMessage::default(); t.text = Some(m.body.clone()); t.context_info = whatsapp_rust::protobuf::MessageField::some(*q); p.extended_text_message = whatsapp_rust::protobuf::MessageField::some(t); }
            }
            p
        }
        Some(f) => {
            use whatsapp_rust::download::MediaType;
            let data = std::fs::read(core.media(f)).map_err(|_| fail("O arquivo não está mais neste computador."))?;
            let ty = match m.r#type.as_str() { "image" => MediaType::Image, "video" => MediaType::Video, "audio" => MediaType::Audio, _ => MediaType::Document };
            let up = client.upload(data, ty, UploadOptions::default()).await.map_err(|_| SendFail { text: "O arquivo não foi enviado.".into(), retry: false })?;
            let (mime, cap) = (m.mime.clone().unwrap_or_default(), (!m.body.is_empty()).then(|| m.body.clone()));
            match m.r#type.as_str() {
                "image" => { let mut o = media::ImageOptions::default().with_mimetype(mime); o.caption = cap; o.context_info = quote; media::image_message(up, o) }
                "video" => { let mut o = media::VideoOptions::default().with_mimetype(mime); o.caption = cap; o.context_info = quote; media::video_message(up, o) }
                "audio" => { let mut o = media::AudioOptions::default().with_mimetype(mime); o.context_info = quote; media::audio_message(up, o) }
                _ => { let mut o = media::DocumentOptions::default().with_mimetype(mime).with_file_name(m.filename.clone().unwrap_or_else(|| "arquivo".into())); o.caption = cap; o.context_info = quote; media::document_message(up, o) }
            }
        }
    };
    let id = client.generate_message_id();
    // O id é gravado antes do envio para que o eco do próprio WhatsApp não duplique a mensagem.
    core.db().execute("UPDATE messages SET wa_id=?, status='enviando' WHERE id=?", params![id.to_string(), m.id])?;
    let request = SendRequest::new(&jid, message).with_options(SendOptions::default().with_message_id(id));
    tokio::time::timeout(Duration::from_secs(60), client.send(request)).await
        .map_err(|_| fail("O WhatsApp não confirmou o envio. Confira no celular antes de repetir."))?
        .map_err(|_| fail("O envio falhou. Confira no celular antes de repetir."))?;
    sent(core, m, l.id)
}
fn sent(core: &Core, m: &Msg, lead_id: i64) -> Result<(), SendFail> {
    let c = core.db();
    c.execute("UPDATE messages SET sent_at=?, status=iif(status='enviando','enviada',status) WHERE id=?", [now(), m.id])?;
    after_sent(&c, lead_id, &m.kind, now())?;
    Ok(())
}
pub fn mark_read(core: &Shared, l: &Lead) {
    if l.unread == 0 { return; }
    let ids: Vec<String> = {
        let c = core.db();
        let q = || -> Res<Vec<String>> {
            let mut s = c.prepare_cached("SELECT wa_id FROM messages WHERE lead_id=? AND dir='in' AND wa_id IS NOT NULL ORDER BY id DESC LIMIT ?")?;
            Ok(s.query_map([l.id, l.unread], |r| r.get(0))?.collect::<Result<_, _>>()?)
        };
        let ids = q().unwrap_or_default();
        let _ = c.execute("UPDATE leads SET unread=0 WHERE id=?", [l.id]);
        ids
    };
    core.changed();
    let (Some(client), Some(jid)) = (core.link.lock().unwrap().as_ref().map(|k| k.client.clone()), l.jid.as_ref().and_then(|j| j.parse::<Jid>().ok())) else { return };
    core.rt.spawn(async move { let r: Vec<&str> = ids.iter().map(String::as_str).collect(); let _ = client.mark_as_read(&jid, None, &r).await; });
}
/// Desconecta o aparelho e apaga a sessão deste computador.
pub fn logout(core: &Shared) {
    let me = core.clone();
    core.task("sair", async move {
        let _ = std::fs::write(me.dir.join("whatsapp.sair"), "");
        let link = me.link.lock().unwrap().as_ref().map(|k| (k.client.clone(), k.stop.clone()));
        match link {
            Some((client, stop)) => { let _ = tokio::time::timeout(Duration::from_secs(10), client.logout()).await; stop.notify_one(); }
            None => forget(&me),
        }
        Ok(())
    });
}
/// Encerra a conexão ao fechar o programa, mantendo a sessão para a próxima vez.
pub fn shutdown(core: &Shared) {
    let stop = core.link.lock().unwrap().as_ref().map(|k| k.stop.clone());
    if let Some(s) = stop { s.notify_one(); for _ in 0..30 { if core.link.lock().unwrap().is_none() { break; } std::thread::sleep(Duration::from_millis(100)); } }
}

fn simulate(core: &Shared, m: &Msg, l: &Lead) -> Result<(), SendFail> {
    let id = format!("SIM{}", m.id);
    core.db().execute("UPDATE messages SET wa_id=?, status='enviando' WHERE id=?", params![id, m.id])?;
    sent(core, m, l.id)?;
    let (me, lead_id, n) = (core.clone(), l.id, m.id);
    core.rt.spawn(async move {
        for (ms, st) in [(1200, "entregue"), (1800, "lida")] { tokio::time::sleep(Duration::from_millis(ms)).await; let _ = set_status(&me.db(), &id, st); me.changed(); }
        tokio::time::sleep(Duration::from_secs(3)).await;
        const REPLIES: [&str; 4] = ["Oi! Pode me explicar melhor como funciona?", "Tenho interesse sim. Vocês fazem site com agendamento online?", "Bom dia! Quanto costuma ficar um projeto desses?", "Legal. Consegue falar comigo amanhã à tarde?"];
        let _ = record(&me.db(), lead_id, &Inbound { wa_id: format!("SIMR{n}"), kind: "text".into(), body: REPLIES[n as usize % 4].into(), at: now(), ..Default::default() });
        me.changed();
        inbound(&me, lead_id);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn le_conteudo() {
        let mut m = proto::Message::default();
        assert!(content(&m).is_none(), "mensagem de sistema é ignorada");
        m.conversation = Some("oi".into());
        assert_eq!(content(&m).unwrap().body, "oi");
        let mut m = proto::Message::default();
        let mut i = proto::message::ImageMessage::default();
        i.caption = Some("foto".into()); i.mimetype = Some("image/jpeg".into());
        m.image_message = whatsapp_rust::protobuf::MessageField::some(i);
        let c = content(&m).unwrap();
        assert_eq!((c.kind, c.body.as_str(), extension(c.mime.as_deref().unwrap())), ("image", "foto", "jpg"));
        assert_eq!(extension("application/x-msdownload"), "bin");
    }
}
