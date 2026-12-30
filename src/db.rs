//! Banco local (SQLite) e configurações.
use rusqlite::{Connection, Params, Row, params};
use serde::{Deserialize, Serialize};

pub type Res<T> = anyhow::Result<T>;
pub trait FromRow: Sized { fn from_row(r: &Row) -> rusqlite::Result<Self>; }

macro_rules! model { ($name:ident { $($f:ident : $t:ty),* $(,)? }) => {
    #[derive(Clone, Debug, Default, PartialEq)] pub struct $name { $(pub $f: $t),* }
    impl FromRow for $name { fn from_row(r: &Row) -> rusqlite::Result<Self> { Ok(Self { $($f: r.get(stringify!($f).trim_start_matches("r#"))?),* }) } }
} }
model!(Lead {
    id: i64, name: String, company: String, phone: Option<String>, jid: Option<String>, segment: String, city: String, address: String,
    website: String, email: String, instagram: String, contact_name: String, contact_role: String, campaign_id: Option<i64>, source: String,
    list_status: String, stage: String, value: i64, score: i64, score_reasons: String, temperature: String, need: String, budget: String,
    urgency: String, next_step: String, lost_reason: String, notes: String, ai_on: bool, needs_human: bool, opt_out: bool, unread: i64,
    waiting_since: Option<i64>, first_out_at: Option<i64>, first_in_at: Option<i64>, last_at: Option<i64>, created_at: i64,
});
model!(Msg {
    id: i64, lead_id: i64, wa_id: Option<String>, dir: String, kind: String, r#type: String, body: String, media: Option<String>, mime: Option<String>,
    filename: Option<String>, quoted_id: Option<i64>, reaction: Option<String>, status: String, error: Option<String>, author: String,
    created_at: i64, sent_at: Option<i64>,
});
model!(Campaign { id: i64, name: String, segment: String, city: String, uf: String, quantity: i64, icp: String, signal: String, template: String, created_at: i64 });
model!(Followup { id: i64, lead_id: i64, due_at: i64, note: String, auto: bool, status: String, created_at: i64 });
model!(Meeting { id: i64, lead_id: i64, starts_at: i64, minutes: i64, title: String, place: String, status: String, created_at: i64 });
model!(Event { id: i64, lead_id: Option<i64>, r#type: String, detail: String, created_at: i64 });

const SCHEMA: &str = "
PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS settings (k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS campaigns (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, segment TEXT NOT NULL, city TEXT NOT NULL, uf TEXT NOT NULL,
  quantity INTEGER NOT NULL, icp TEXT NOT NULL DEFAULT '', signal TEXT NOT NULL DEFAULT 'sem_site',
  template TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS leads (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, company TEXT NOT NULL DEFAULT '',
  phone TEXT, phone_key TEXT UNIQUE, jid TEXT UNIQUE, source_ref TEXT UNIQUE,
  segment TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '', address TEXT NOT NULL DEFAULT '',
  website TEXT NOT NULL DEFAULT '', email TEXT NOT NULL DEFAULT '', instagram TEXT NOT NULL DEFAULT '',
  contact_name TEXT NOT NULL DEFAULT '', contact_role TEXT NOT NULL DEFAULT '',
  campaign_id INTEGER REFERENCES campaigns ON DELETE SET NULL,
  source TEXT NOT NULL DEFAULT 'manual', list_status TEXT NOT NULL DEFAULT 'aprovado',
  stage TEXT NOT NULL DEFAULT 'novo', value INTEGER NOT NULL DEFAULT 0,
  score INTEGER NOT NULL DEFAULT 0, score_reasons TEXT NOT NULL DEFAULT '[]', temperature TEXT NOT NULL DEFAULT '',
  need TEXT NOT NULL DEFAULT '', budget TEXT NOT NULL DEFAULT '', urgency TEXT NOT NULL DEFAULT '',
  next_step TEXT NOT NULL DEFAULT '', lost_reason TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '',
  ai_on INTEGER NOT NULL DEFAULT 1, needs_human INTEGER NOT NULL DEFAULT 0, opt_out INTEGER NOT NULL DEFAULT 0,
  unread INTEGER NOT NULL DEFAULT 0, waiting_since INTEGER, first_out_at INTEGER, first_in_at INTEGER, last_at INTEGER,
  created_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS leads_last ON leads(last_at);
CREATE TABLE IF NOT EXISTS messages (
  id INTEGER PRIMARY KEY, lead_id INTEGER NOT NULL REFERENCES leads ON DELETE CASCADE,
  wa_id TEXT UNIQUE, dir TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'resposta',
  type TEXT NOT NULL DEFAULT 'text', body TEXT NOT NULL DEFAULT '',
  media TEXT, mime TEXT, filename TEXT, quoted_id INTEGER, reaction TEXT,
  status TEXT NOT NULL, error TEXT, author TEXT NOT NULL, cold INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, sent_at INTEGER);
CREATE INDEX IF NOT EXISTS messages_lead ON messages(lead_id, id);
CREATE INDEX IF NOT EXISTS messages_status ON messages(status);
CREATE TABLE IF NOT EXISTS followups (
  id INTEGER PRIMARY KEY, lead_id INTEGER NOT NULL REFERENCES leads ON DELETE CASCADE,
  due_at INTEGER NOT NULL, note TEXT NOT NULL DEFAULT '', auto INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'pendente', created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS meetings (
  id INTEGER PRIMARY KEY, lead_id INTEGER NOT NULL REFERENCES leads ON DELETE CASCADE,
  starts_at INTEGER NOT NULL, minutes INTEGER NOT NULL DEFAULT 30, title TEXT NOT NULL,
  place TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'agendada', created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY, lead_id INTEGER REFERENCES leads ON DELETE CASCADE,
  type TEXT NOT NULL, detail TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS events_lead ON events(lead_id, id);";

pub fn open(path: &std::path::Path) -> Res<Connection> { let c = Connection::open(path)?; c.execute_batch(SCHEMA)?; Ok(c) }
pub fn now() -> i64 { chrono::Utc::now().timestamp_millis() }

pub fn all<T: FromRow>(c: &Connection, sql: &str, p: impl Params) -> Res<Vec<T>> {
    let mut s = c.prepare_cached(sql)?;
    let r = s.query_map(p, |r| T::from_row(r))?.collect::<Result<_, _>>()?;
    Ok(r)
}
pub fn one<T: FromRow>(c: &Connection, sql: &str, p: impl Params) -> Res<Option<T>> { Ok(all(c, sql, p)?.into_iter().next()) }
/// Primeira coluna de uma linha; None se não houver linha.
pub fn val<T: rusqlite::types::FromSql>(c: &Connection, sql: &str, p: impl Params) -> Res<Option<T>> {
    let mut s = c.prepare_cached(sql)?;
    let mut rows = s.query(p)?;
    Ok(match rows.next()? { Some(r) => r.get(0)?, None => None })
}
pub fn count(c: &Connection, sql: &str, p: impl Params) -> Res<i64> { Ok(val(c, sql, p)?.unwrap_or(0)) }
pub fn log(c: &Connection, kind: &str, detail: &str, lead: Option<i64>) -> Res<()> {
    c.execute("INSERT INTO events(type,detail,lead_id,created_at) VALUES(?,?,?,?)", params![kind, detail, lead, now()])?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Só fica verdadeiro depois que a pessoa informa a empresa, no primeiro uso.
    pub ready: bool,
    pub company: String, pub offer: String, pub tone: String, pub rules: String, pub site: String,
    /// manual, aprovacao ou automatico
    pub autonomy: String,
    /// Provedor da IA, um modelo escolhido para cada provedor e o endereço usado em "Outro endereço".
    pub ai_provider: String, pub ai_models: std::collections::BTreeMap<String, String>, pub ai_url: String,
    pub daily_limit: i64, pub min_interval_sec: i64, pub hour_start: u32, pub hour_end: u32, pub weekends: bool,
    pub followup_days: i64, pub followup_max: i64, pub goal_contacts: i64, pub goal_meetings: i64, pub dark: bool, pub auto_update: bool,
}
impl Default for Settings {
    fn default() -> Self { Self {
        ready: false, company: String::new(),
        offer: String::new(),
        tone: "Próximo, direto e profissional. Frases curtas, sem jargão e sem pressão.".into(),
        rules: "Não informe preços nem prazos sem confirmação da equipe.".into(),
        site: String::new(), autonomy: "aprovacao".into(),
        ai_provider: "anthropic".into(), ai_models: Default::default(), ai_url: String::new(),
        daily_limit: 30, min_interval_sec: 120, hour_start: 9, hour_end: 18, weekends: false,
        followup_days: 3, followup_max: 2, goal_contacts: 60, goal_meetings: 4, dark: true, auto_update: true,
    } }
}
impl Settings {
    pub fn ai_model(&self) -> String { self.ai_models.get(&self.ai_provider).cloned().unwrap_or_else(|| if self.ai_provider == "anthropic" { crate::ai::MODEL.into() } else { String::new() }) }
    /// O que a tela de primeiro uso mostra. A primeira publicação gravava os dados da Lumen sem perguntar: eles não valem como resposta.
    pub fn first_run(mut self) -> Self {
        if self.company.trim() == "Lumen Connection" { (self.company, self.offer, self.site) = Default::default(); }
        self
    }
}
pub fn settings(c: &Connection) -> Settings {
    val::<String>(c, "SELECT v FROM settings WHERE k='app'", []).ok().flatten().and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
}
pub fn save_settings(c: &Connection, s: &Settings) -> Res<()> {
    c.execute("INSERT INTO settings(k,v) VALUES('app',?) ON CONFLICT(k) DO UPDATE SET v=excluded.v", [serde_json::to_string(s)?])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn primeiro_uso_pede_a_empresa() {
        let c = open(std::path::Path::new(":memory:")).unwrap();
        let s = settings(&c);
        assert!(!s.ready && s.company.is_empty() && s.offer.is_empty() && s.site.is_empty());
        // Ajustes gravados pela primeira publicação não têm o campo `ready`.
        let old = |company: &str| { c.execute("INSERT INTO settings(k,v) VALUES('app',?) ON CONFLICT(k) DO UPDATE SET v=excluded.v", [format!(r#"{{"company":"{company}","offer":"X","daily_limit":12}}"#)]).unwrap(); let s = settings(&c); assert!(!s.ready); s.first_run() };
        let s = old("Lumen Connection");
        assert_eq!((s.company.as_str(), s.offer.as_str(), s.daily_limit), ("", "", 12));
        assert_eq!(old("Padaria Sol").company, "Padaria Sol");
    }
}
