//! O motor: fila de envio, respostas da IA, retomadas e mensagens de campanha.
use crate::{ai::{self, AiOut, Task}, crm::*, db::*, rules::fill_template, search, update, wa};
use anyhow::anyhow;
use chrono::{Datelike, Local, Timelike};
use rusqlite::{Connection, params};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::{Arc, Mutex, MutexGuard, OnceLock, atomic::{AtomicBool, AtomicU64, Ordering}}, time::Duration};

pub struct Core {
    pub db: Mutex<Connection>, pub rt: tokio::runtime::Handle, pub ctx: OnceLock<eframe::egui::Context>, pub dir: PathBuf, pub demo: bool,
    pub version: AtomicU64, pub alert: AtomicBool, pub wa: Mutex<wa::Info>, pub link: Mutex<Option<wa::Link>>,
    pub toasts: Mutex<Vec<(String, bool)>>, pub busy: Mutex<HashSet<String>>, pub suggestion: Mutex<HashMap<i64, String>>,
    pub ai: Mutex<Option<ai::Ai>>, pub ai_key: AtomicBool, pub models: Mutex<(String, Vec<ai::Model>)>, pub google: Mutex<Option<String>>,
    pub update: Mutex<update::State>, pub reopen: AtomicBool,
    sending: tokio::sync::Mutex<()>, waiting: Mutex<HashMap<i64, u64>>, pub ai_wait: Duration,
}
pub type Shared = Arc<Core>;
const COLD: &str = "(m.kind IN ('abordagem','followup') OR l.first_in_at IS NULL)";
const MAX_AI_ROW: i64 = 6;

impl Core {
    pub fn new(db: Connection, dir: PathBuf, demo: bool, rt: tokio::runtime::Handle) -> Shared {
        Arc::new(Self { db: Mutex::new(db), rt, ctx: OnceLock::new(), dir, demo, version: AtomicU64::new(1), alert: AtomicBool::new(false),
            wa: Mutex::new(wa::Info::new(demo)), link: Mutex::new(None), toasts: Default::default(), busy: Default::default(), suggestion: Default::default(),
            ai: Mutex::new(None), ai_key: AtomicBool::new(false), models: Default::default(), google: Mutex::new(None), update: Default::default(), reopen: AtomicBool::new(false), sending: Default::default(), waiting: Default::default(), ai_wait: Duration::from_secs(8) })
    }
    pub fn db(&self) -> MutexGuard<'_, Connection> { self.db.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn media(&self, file: &str) -> PathBuf { self.dir.join("midia").join(file) }
    /// Algo mudou: a tela recarrega os dados e se redesenha.
    pub fn changed(&self) { self.version.fetch_add(1, Ordering::Relaxed); if let Some(c) = self.ctx.get() { c.request_repaint(); } }
    pub fn toast(&self, text: impl Into<String>, bad: bool) { self.toasts.lock().unwrap().push((text.into(), bad)); self.changed(); }
    pub fn is_busy(&self, k: &str) -> bool { self.busy.lock().unwrap().contains(k) }
    pub fn ai_on(&self) -> bool { self.ai.lock().unwrap().is_some() }
    /// Roda uma tarefa em segundo plano, uma por chave, avisando se der errado.
    pub fn task<F>(self: &Arc<Self>, key: impl Into<String>, f: F) where F: Future<Output = Res<()>> + Send + 'static {
        let (me, key) = (self.clone(), key.into());
        if !self.busy.lock().unwrap().insert(key.clone()) { return; }
        self.rt.spawn(async move {
            if let Err(e) = f.await { me.toast(e.to_string(), true); }
            me.busy.lock().unwrap().remove(&key);
            me.changed();
        });
    }
}

fn secret(k: &str, env: &str) -> Option<String> { keyring::Entry::new("Zap Connection", k).ok().and_then(|e| e.get_password().ok()).or_else(|| std::env::var(env).ok()).filter(|v| !v.trim().is_empty()) }
fn ai_secret(s: &Settings) -> Option<String> { secret(&ai::provider(&s.ai_provider).secret(), if s.ai_provider == "anthropic" { "ANTHROPIC_API_KEY" } else { "" }) }
/// Lê as chaves do Cofre de Credenciais do Windows (ou do ambiente) e liga a IA escolhida e o Google Places.
pub fn load_keys(core: &Core) {
    let s = settings(&core.db());
    let key = ai_secret(&s);
    core.ai_key.store(key.is_some(), Ordering::Relaxed);
    *core.ai.lock().unwrap() = ai::Ai::from(&s, key);
    *core.google.lock().unwrap() = secret("google", "GOOGLE_PLACES_API_KEY");
}
/// Busca a lista de modelos do provedor escolhido.
pub fn list_models(core: &Shared) {
    let me = core.clone();
    core.task("modelos", async move {
        let s = settings(&me.db());
        let id = s.ai_provider.clone();
        let key = ai_secret(&s);
        let l = tokio::task::spawn_blocking(move || ai::models(&s, key)).await??;
        if l.is_empty() { return Err(anyhow!("Nenhum modelo de texto encontrado neste provedor.")); }
        *me.models.lock().unwrap() = (id, l);
        Ok(())
    });
}
/// Faz um pedido fictício para conferir chave, modelo e formato.
pub fn test_ai(core: &Shared) {
    let me = core.clone();
    core.task("testeia", async move {
        let Some(ai) = me.ai.lock().unwrap().clone() else { return Ok(()) };
        let p = ai::sample(&settings(&me.db()));
        let o = ai.write(p).await?;
        me.toast(format!("A IA funcionou e escreveu: {}", o.mensagem.chars().take(160).collect::<String>()), false);
        Ok(())
    });
}
/// Guarda ou apaga uma chave no Cofre de Credenciais do Windows.
pub fn save_key(core: &Core, name: &str, value: &str) -> Res<()> {
    let e = keyring::Entry::new("Zap Connection", name)?;
    if value.trim().is_empty() { let _ = e.delete_credential(); } else { e.set_password(value.trim())?; }
    load_keys(core);
    core.changed();
    Ok(())
}

pub fn cold_today(c: &Connection) -> i64 {
    let start = Local::now().date_naive().and_hms_opt(0, 0, 0).and_then(|d| d.and_local_timezone(Local).earliest()).map_or(0, |d| d.timestamp_millis());
    count(c, "SELECT count(*) FROM messages WHERE cold=1 AND sent_at>=?", [start]).unwrap_or(0)
}
/// Por que a fila de prospecção está parada agora. None se pode enviar.
pub fn cold_block(c: &Connection, connected: bool, at: chrono::DateTime<Local>) -> Option<String> {
    let s = settings(c);
    if !connected { return Some("WhatsApp desconectado".into()); }
    if !s.weekends && at.weekday().num_days_from_monday() > 4 { return Some("Retoma na segunda-feira".into()); }
    if at.hour() < s.hour_start || at.hour() >= s.hour_end { return Some(format!("Envia das {}h às {}h", s.hour_start, s.hour_end)); }
    if cold_today(c) >= s.daily_limit { return Some(format!("Limite de {} por dia atingido", s.daily_limit)); }
    None
}
/// Próxima mensagem da fila. Respostas saem na hora; primeiros contatos respeitam horário, limite e intervalo.
pub fn pick(c: &Connection, at: chrono::DateTime<Local>) -> Res<Option<Msg>> {
    let sql = |cond: &str| format!("SELECT m.* FROM messages m JOIN leads l ON l.id=m.lead_id WHERE m.status='fila' AND {cond} ORDER BY m.id LIMIT 1");
    if let Some(m) = one(c, &sql(&format!("NOT {COLD}")), [])? { return Ok(Some(m)); }
    if cold_block(c, true, at).is_some() { return Ok(None); }
    let last: i64 = val(c, "SELECT max(sent_at) FROM messages WHERE cold=1", [])?.flatten().unwrap_or(0);
    if at.timestamp_millis() - last < settings(c).min_interval_sec * 1000 { return Ok(None); }
    let m: Option<Msg> = one(c, &sql(COLD), [])?;
    if let Some(m) = &m { c.execute("UPDATE messages SET cold=1 WHERE id=?", [m.id])?; }
    Ok(m)
}
pub async fn tick(core: &Shared) -> Res<()> {
    let Ok(_guard) = core.sending.try_lock() else { return Ok(()) };
    if core.wa.lock().unwrap().state != wa::State::On { return Ok(()); }
    let picked = { let c = core.db(); match pick(&c, Local::now())? { Some(m) => Some((lead(&c, m.lead_id)?, m)), None => None } };
    let Some((l, m)) = picked else { return Ok(()) };
    if l.opt_out { core.db().execute("DELETE FROM messages WHERE id=?", [m.id])?; return Ok(()); }
    if let Err(e) = wa::send(core, &m, &l).await {
        if e.retry { core.db().execute("UPDATE messages SET status='fila', wa_id=NULL, cold=0 WHERE id=?", [m.id])?; }
        else { core.db().execute("UPDATE messages SET status='falhou', error=? WHERE id=?", params![e.text, m.id])?; }
    }
    core.changed();
    Ok(())
}

pub fn apply_insight(c: &Connection, id: i64, o: &AiOut) -> Res<()> {
    let t = if o.temperatura == "indefinido" { "" } else { &o.temperatura };
    c.execute("UPDATE leads SET temperature=iif(?1='',temperature,?1), need=iif(?2='',need,?2), budget=iif(?3='',budget,?3), urgency=iif(?4='',urgency,?4),
        next_step=iif(?5='',next_step,?5), needs_human=max(needs_human,?6) WHERE id=?7", params![t, o.necessidade, o.orcamento, o.urgencia, o.proximo_passo, o.chamar_pessoa, id])?;
    if o.qualificado { advance(c, id, "qualificado")?; }
    Ok(())
}
/// Escreve com a IA, ou com o modelo da campanha quando a IA está desligada.
pub async fn compose(core: &Shared, task: Task, id: i64, hint: &str) -> Res<AiOut> {
    let ai = core.ai.lock().unwrap().clone();
    if let Some(ai) = ai {
        let p = { let c = core.db(); ai::prompt(&c, task, &lead(&c, id)?, hint)? };
        return ai.write(p).await;
    }
    if task == Task::Reply { return Err(anyhow!("A IA está desligada. Escolha uma em Ajustes para usar sugestões.")); }
    let c = core.db();
    let (l, s) = (lead(&c, id)?, settings(&c));
    let own: Option<String> = val(&c, "SELECT template FROM campaigns WHERE id=?", [l.campaign_id])?;
    let t = match (task, own.filter(|t| !t.trim().is_empty())) {
        (Task::Opener, Some(t)) => t,
        (Task::Opener, None) => format!("Olá! Aqui é da {}. Encontrei a {{empresa}} pesquisando negócios em {{cidade}} e gostaria de apresentar o nosso trabalho. Faz sentido conversarmos? Se preferir não receber mensagens, é só avisar.", s.company),
        _ => "Olá! Passando para retomar o contato com a {empresa}. Ainda faz sentido conversarmos sobre isso? Se não for o momento, sem problema.".into(),
    };
    Ok(AiOut { mensagem: fill_template(&t, if l.company.is_empty() { &l.name } else { &l.company }, &l.contact_name, &l.city), ..Default::default() })
}

/// Chegou mensagem nova: espera a pessoa terminar de escrever e só então responde.
pub fn inbound(core: &Shared, id: i64) {
    core.alert.store(true, Ordering::Relaxed);
    let turn = { let mut w = core.waiting.lock().unwrap(); let t = w.entry(id).or_default(); *t += 1; *t };
    let me = core.clone();
    core.rt.spawn(async move {
        tokio::time::sleep(me.ai_wait).await;
        if me.waiting.lock().unwrap().get(&id) != Some(&turn) { return; }
        if let Err(e) = answer(&me, id).await { let _ = log(&me.db(), "ia_erro", &e.to_string(), Some(id)); }
        me.changed();
    });
}
pub async fn answer(core: &Shared, id: i64) -> Res<()> {
    let last = |c: &Connection| count(c, "SELECT coalesce(max(id),0) FROM messages WHERE lead_id=? AND status<>'rascunho'", [id]);
    let before = { let c = core.db(); let l = lead(&c, id)?; if !core.ai_on() || settings(&c).autonomy == "manual" || !l.ai_on || l.opt_out { return Ok(()); } last(&c)? };
    let o = compose(core, Task::Reply, id, "").await?;
    let c = core.db();
    let l = lead(&c, id)?;
    // Alguém respondeu ou chegou outra mensagem enquanto a IA escrevia: descarta.
    if last(&c)? != before || l.opt_out || !l.ai_on { return Ok(()); }
    apply_insight(&c, id, &o)?;
    if o.mensagem.is_empty() { return Ok(()); }
    let row = count(&c, "SELECT count(*) FROM (SELECT author FROM messages WHERE lead_id=? AND dir='out' AND status<>'rascunho' ORDER BY id DESC LIMIT ?) WHERE author='ia'", [id, MAX_AI_ROW])?;
    let auto = settings(&c).autonomy == "automatico" && !o.chamar_pessoa && row < MAX_AI_ROW;
    drop_drafts(&c, id)?;
    queue_message(&c, &Out { lead_id: id, body: &o.mensagem, kind: "resposta", draft: !auto, author: "ia", ..Default::default() })?;
    Ok(())
}
/// Sugestão pedida na conversa: preenche o campo de escrita, sem enviar.
pub fn suggest(core: &Shared, id: i64, hint: String) {
    let me = core.clone();
    core.task(format!("ia{id}"), async move {
        let started = { let c = me.db(); lead(&c, id)?.first_out_at.is_some() || lead(&c, id)?.first_in_at.is_some() };
        let t = if started { Task::Reply } else { Task::Opener };
        let o = compose(&me, t, id, &hint).await?;
        if t == Task::Reply { apply_insight(&me.db(), id, &o)?; }
        me.suggestion.lock().unwrap().insert(id, o.mensagem);
        Ok(())
    });
}

pub async fn run_followups(core: &Shared) -> Res<()> {
    let due: Vec<Followup> = all(&core.db(), "SELECT f.* FROM followups f JOIN leads l ON l.id=f.lead_id WHERE f.auto=1 AND f.status='pendente' AND f.due_at<=? AND l.opt_out=0 AND l.stage NOT IN ('ganho','perdido') ORDER BY f.due_at LIMIT 5", [now()])?;
    for f in due {
        let o = match compose(core, Task::Followup, f.lead_id, "").await {
            Ok(o) => o,
            Err(e) => { let c = core.db(); log(&c, "ia_erro", &e.to_string(), Some(f.lead_id))?; c.execute("UPDATE followups SET due_at=? WHERE id=?", [now() + 3_600_000, f.id])?; continue; }
        };
        let c = core.db();
        if c.execute("UPDATE followups SET status='feito' WHERE id=? AND status='pendente'", [f.id])? == 0 || o.mensagem.is_empty() { continue; }
        let ia = core.ai_on();
        queue_message(&c, &Out { lead_id: f.lead_id, body: &o.mensagem, kind: "followup", draft: !(ia && settings(&c).autonomy == "automatico"), author: if ia { "ia" } else { "modelo" }, ..Default::default() })?;
        drop(c);
        core.changed();
    }
    Ok(())
}
/// Primeiras mensagens de uma campanha, sempre como rascunho para aprovação.
pub async fn openers(core: &Shared, campaign: i64) -> Res<i64> {
    let ids: Vec<i64> = { let c = core.db(); let mut s = c.prepare(OPENERS)?; s.query_map([campaign], |r| r.get(0))?.collect::<Result<_, _>>()? };
    let mut made = 0;
    for id in ids {
        let o = compose(core, Task::Opener, id, "").await?;
        let c = core.db();
        if o.mensagem.is_empty() || count(&c, "SELECT count(*) FROM messages WHERE lead_id=?", [id])? > 0 { continue; }
        queue_message(&c, &Out { lead_id: id, body: &o.mensagem, kind: "abordagem", draft: true, author: if core.ai_on() { "ia" } else { "modelo" }, ..Default::default() })?;
        drop(c);
        made += 1;
        core.changed();
    }
    Ok(made)
}
const OPENERS: &str = "SELECT id FROM leads l WHERE campaign_id=? AND list_status='aprovado' AND phone IS NOT NULL AND opt_out=0 AND first_out_at IS NULL AND first_in_at IS NULL AND NOT EXISTS (SELECT 1 FROM messages WHERE lead_id=l.id) ORDER BY score DESC LIMIT 100";
pub fn openers_left(c: &Connection, campaign: i64) -> i64 { count(c, &format!("SELECT count(*) FROM ({OPENERS})"), [campaign]).unwrap_or(0) }

/// Busca empresas para a campanha. Tudo entra como pendente de aprovação.
pub fn find_companies(core: &Shared, campaign: i64) {
    let me = core.clone();
    core.task(format!("busca{campaign}"), async move {
        let camp: Campaign = one(&me.db(), "SELECT * FROM campaigns WHERE id=?", [campaign])?.ok_or_else(|| anyhow!("Campanha não encontrada."))?;
        let key = me.google.lock().unwrap().clone();
        let (cc, k2) = (camp.clone(), key.clone());
        let found = tokio::task::spawn_blocking(move || search::search(k2.as_deref(), &cc.segment, &cc.city, &cc.uf, &cc.icp)).await??;
        let (total, mut added) = (found.len(), 0);
        let mut list = found;
        list.sort_by_key(|f| (f.phone.is_none(), f.website.is_empty() != (camp.signal != "com_site")));
        {
            let mut c = me.db();
            let tx = c.transaction()?;
            for f in list {
                if added >= camp.quantity { break; }
                let n = NewLead { name: f.name, phone: f.phone, source: if key.is_some() { "google".into() } else { "osm".into() }, source_ref: Some(f.reference), segment: camp.segment.clone(), city: camp.city.clone(),
                    address: f.address, website: f.website, email: f.email, instagram: f.instagram, contact_name: String::new(), campaign_id: Some(campaign), pending: true };
                if create_lead(&tx, &n)?.is_some() { added += 1; }
            }
            tx.commit()?;
        }
        me.toast(if added > 0 { format!("{added} empresas novas na lista") } else { format!("Nenhuma empresa nova entre as {total} encontradas") }, false);
        Ok(())
    });
}

pub fn start(core: &Shared) {
    // O programa fechou durante um envio: não repete sozinho para não mandar em dobro.
    let _ = core.db().execute("UPDATE messages SET status='falhou', error='O envio foi interrompido. Confira no celular antes de repetir.' WHERE status='enviando'", []);
    let me = core.clone();
    core.rt.spawn(async move {
        let mut n = 0u32;
        loop {
            if let Err(e) = tick(&me).await { me.toast(e.to_string(), true); }
            if n % 30 == 0 { if let Err(e) = run_followups(&me).await { me.toast(e.to_string(), true); } }
            n = n.wrapping_add(1);
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use anthropic::{transport::mock::MockHttpClient, types::beta::messages::BetaMessage};
    use chrono::TimeZone;
    fn core() -> Shared {
        let dir = std::env::temp_dir().join(format!("zap-teste-{}-{}", std::process::id(), now()));
        Core::new(open(std::path::Path::new(":memory:")).unwrap(), dir, true, tokio::runtime::Handle::current())
    }
    fn new(c: &Connection, name: &str, phone: &str) -> i64 { create_lead(c, &NewLead { name: name.into(), phone: Some(phone.into()), ..Default::default() }).unwrap().unwrap() }
    fn msg(c: &Connection, id: i64, kind: &str) -> i64 { queue_message(c, &Out { lead_id: id, body: "oi", kind, ..Default::default() }).unwrap() }
    fn receive(c: &Connection, id: i64, w: &str) { record(c, id, &Inbound { wa_id: w.into(), kind: "text".into(), body: "Quero um site".into(), at: now(), ..Default::default() }).unwrap(); }
    fn reply(core: &Core, chama: bool) -> MockHttpClient {
        let api = MockHttpClient::new();
        let t = json(&chama);
        api.push_message(BetaMessage::mock(t));
        *core.ai.lock().unwrap() = Some(ai::Ai::Claude(api.client(), ai::MODEL.into()));
        api
    }
    fn json(chama: &bool) -> String { format!(r#"{{"mensagem":" Claro! ","temperatura":"quente","qualificado":true,"necessidade":"Site","orcamento":"","urgencia":"","proximo_passo":"Reunião","chamar_pessoa":{chama}}}"#) }

    #[tokio::test] async fn fila_respeita_horario_limite_e_intervalo() {
        let k = core(); let c = k.db();
        let mut s = settings(&c); s.daily_limit = 1; save_settings(&c, &s).unwrap();
        let (a, b) = (new(&c, "A", "5583999990001"), new(&c, "B", "5583999990002"));
        let first = msg(&c, a, "abordagem");
        let tue = |h| Local.with_ymd_and_hms(2026, 12, 29, h, 0, 0).unwrap();
        assert!(pick(&c, tue(8)).unwrap().is_none(), "antes das 9h");
        assert!(pick(&c, tue(18)).unwrap().is_none(), "depois das 18h");
        assert!(pick(&c, Local.with_ymd_and_hms(2026, 12, 27, 10, 0, 0).unwrap()).unwrap().is_none(), "domingo");
        c.execute("INSERT INTO messages(lead_id,dir,status,author,cold,created_at,sent_at) VALUES(?,'out','enviada','ia',1,0,?)", [b, tue(10).timestamp_millis() - 60_000]).unwrap();
        assert!(pick(&c, tue(10)).unwrap().is_none(), "intervalo");
        c.execute("UPDATE messages SET sent_at=1 WHERE cold=1", []).unwrap();
        assert_eq!(pick(&c, tue(10)).unwrap().unwrap().id, first);
        c.execute("UPDATE messages SET status='enviada', sent_at=? WHERE id=?", [now(), first]).unwrap();
        msg(&c, b, "abordagem");
        assert_eq!(cold_block(&c, true, tue(11)).unwrap(), "Limite de 1 por dia atingido");
        receive(&c, b, "X");
        let r = msg(&c, b, "resposta");
        assert_eq!(pick(&c, tue(22)).unwrap().unwrap().id, r, "resposta sai a qualquer hora");
    }
    #[tokio::test] async fn ia_responde_conforme_autonomia() {
        for (mode, chama, expected) in [("aprovacao", false, "rascunho"), ("automatico", false, "fila"), ("automatico", true, "rascunho")] {
            let k = core();
            let id = { let c = k.db(); let mut s = settings(&c); s.autonomy = mode.into(); save_settings(&c, &s).unwrap(); let id = new(&c, "A", "5583999990001"); receive(&c, id, "X"); id };
            let api = reply(&k, chama);
            answer(&k, id).await.unwrap();
            let c = k.db();
            let m: Msg = one(&c, "SELECT * FROM messages WHERE dir='out'", []).unwrap().unwrap();
            assert_eq!((m.status.as_str(), m.body.as_str(), m.author.as_str()), (expected, "Claro!", "ia"));
            let l = lead(&c, id).unwrap();
            assert_eq!((l.stage.as_str(), l.temperature.as_str(), l.need.as_str(), l.needs_human), ("qualificado", "quente", "Site", chama));
            assert_eq!(api.requests().len(), 1);
        }
    }
    #[tokio::test] async fn ia_manual_ou_desligada_nao_responde() {
        let k = core();
        let id = { let c = k.db(); let mut s = settings(&c); s.autonomy = "manual".into(); save_settings(&c, &s).unwrap(); let id = new(&c, "A", "5583999990001"); receive(&c, id, "X"); id };
        let api = reply(&k, false);
        answer(&k, id).await.unwrap();
        assert_eq!(api.requests().len(), 0);
    }
    #[tokio::test] async fn campanha_sem_ia_usa_modelo_e_vira_rascunho() {
        let k = core();
        let camp = { let c = k.db();
            c.execute("INSERT INTO campaigns(name,segment,city,uf,quantity,template,created_at) VALUES('C','saude','João Pessoa','PB',10,'Oi {empresa}, de {cidade}!',0)", []).unwrap();
            let camp = c.last_insert_rowid();
            for (n, p, pending) in [("A", Some("5583999990001"), false), ("B", None, false), ("C", Some("5583999990003"), true)] {
                create_lead(&c, &NewLead { name: n.into(), phone: p.map(Into::into), city: "João Pessoa".into(), campaign_id: Some(camp), pending, ..Default::default() }).unwrap();
            }
            assert_eq!(openers_left(&c, camp), 1);
            camp };
        assert_eq!(openers(&k, camp).await.unwrap(), 1);
        assert_eq!(openers(&k, camp).await.unwrap(), 0, "não repete");
        let m: Msg = one(&k.db(), "SELECT * FROM messages", []).unwrap().unwrap();
        assert_eq!((m.body.as_str(), m.status.as_str(), m.kind.as_str()), ("Oi A, de João Pessoa!", "rascunho", "abordagem"));
    }
    #[tokio::test] async fn retomada_vencida_vira_rascunho() {
        let k = core();
        { let c = k.db(); let id = new(&c, "A", "5583999990001"); after_sent(&c, id, "abordagem", now() - 4 * 86_400_000).unwrap(); }
        run_followups(&k).await.unwrap();
        let c = k.db();
        let m: Msg = one(&c, "SELECT * FROM messages", []).unwrap().unwrap();
        assert_eq!((m.kind.as_str(), m.status.as_str()), ("followup", "rascunho"));
    }
    #[tokio::test] async fn envio_simulado_completo() {
        let k = core();
        let id = { let c = k.db(); let id = new(&c, "A", "5583999990001"); receive(&c, id, "X"); msg(&c, id, "resposta"); id };
        tick(&k).await.unwrap();
        let c = k.db();
        let l = lead(&c, id).unwrap();
        assert_eq!((l.stage.as_str(), l.unread, l.waiting_since), ("contatado", 0, None));
        assert_eq!(history(&c, id, 9).unwrap().last().unwrap().status, "enviada");
    }
}
