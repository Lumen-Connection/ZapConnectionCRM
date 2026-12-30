//! O que muda num lead quando mensagens saem, chegam ou a pessoa pede para sair.
use crate::{db::*, rules::*};
use rusqlite::{Connection, OptionalExtension, params};

pub fn lead(c: &Connection, id: i64) -> Res<Lead> { one(c, "SELECT * FROM leads WHERE id=?", [id])?.ok_or_else(|| anyhow::anyhow!("Este lead não existe mais.")) }

/// Avança a etapa: nunca volta e nunca reabre um lead encerrado.
pub fn advance(c: &Connection, id: i64, to: &str) -> Res<()> {
    let l = lead(c, id)?;
    if l.stage == "ganho" || l.stage == "perdido" || stage_index(&l.stage) >= stage_index(to) { return Ok(()); }
    set_stage(c, id, to, "")
}
pub fn set_stage(c: &Connection, id: i64, to: &str, reason: &str) -> Res<()> {
    c.execute("UPDATE leads SET stage=?, lost_reason=? WHERE id=?", params![to, reason, id])?;
    if to == "ganho" || to == "perdido" { c.execute("UPDATE followups SET status='cancelado' WHERE lead_id=? AND status='pendente' AND auto=1", [id])?; }
    log(c, "etapa", stage_name(to), Some(id))
}
pub fn rescore(c: &Connection, id: i64) -> Res<()> {
    let l = lead(c, id)?;
    let sig: Option<String> = val(c, "SELECT signal FROM campaigns WHERE id=?", [l.campaign_id])?;
    let (s, r) = score(l.phone.as_deref(), &l.website, &l.instagram, &l.address, &l.contact_name, sig.as_deref().unwrap_or("neutro"));
    c.execute("UPDATE leads SET score=?, score_reasons=? WHERE id=?", params![s, serde_json::to_string(&r)?, id])?;
    Ok(())
}
pub fn find_by_phone(c: &Connection, phone: &str) -> Res<Option<Lead>> { one(c, "SELECT * FROM leads WHERE phone_key=?", [phone_key(phone)]) }

#[derive(Default, Clone)]
pub struct NewLead {
    pub name: String, pub phone: Option<String>, pub source: String, pub source_ref: Option<String>, pub segment: String, pub city: String, pub address: String,
    pub website: String, pub email: String, pub instagram: String, pub contact_name: String, pub campaign_id: Option<i64>, pub pending: bool,
}
/// Cria o lead. None se o telefone ou a origem já existem.
pub fn create_lead(c: &Connection, n: &NewLead) -> Res<Option<i64>> {
    let id: Option<i64> = c.query_row("INSERT INTO leads(name,company,phone,phone_key,source_ref,source,segment,city,address,website,email,instagram,contact_name,campaign_id,list_status,created_at)
        VALUES(?1,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15) ON CONFLICT DO NOTHING RETURNING id",
        params![n.name.trim(), n.phone, n.phone.as_deref().map(phone_key), n.source_ref, n.source, n.segment, n.city, n.address, n.website, n.email, n.instagram, n.contact_name,
            n.campaign_id, if n.pending { "pendente" } else { "aprovado" }, now()], |r| r.get(0)).optional()?;
    if let Some(id) = id { rescore(c, id)?; }
    Ok(id)
}

#[derive(Default)]
pub struct Out<'a> { pub lead_id: i64, pub body: &'a str, pub kind: &'a str, pub draft: bool, pub author: &'a str, pub quoted_id: Option<i64>, pub file: Option<(&'a str, &'a str, &'a str, &'a str)> }
pub fn queue_message(c: &Connection, m: &Out) -> Res<i64> {
    let (ty, media, mime, name) = match m.file { Some((t, f, mi, n)) => (t, Some(f), Some(mi), Some(n)), None => ("text", None, None, None) };
    c.execute("INSERT INTO messages(lead_id,dir,kind,type,body,media,mime,filename,quoted_id,status,author,created_at) VALUES(?,'out',?,?,?,?,?,?,?,?,?,?)",
        params![m.lead_id, m.kind, ty, m.body, media, mime, name, m.quoted_id, if m.draft { "rascunho" } else { "fila" }, m.author, now()])?;
    Ok(c.last_insert_rowid())
}
pub fn drop_drafts(c: &Connection, id: i64) -> Res<()> { c.execute("DELETE FROM messages WHERE lead_id=? AND status='rascunho'", [id])?; Ok(()) }

/// O WhatsApp confirmou a saída da mensagem (pelo CRM ou direto do celular).
pub fn after_sent(c: &Connection, id: i64, kind: &str, at: i64) -> Res<()> {
    c.execute("UPDATE leads SET first_out_at=coalesce(first_out_at,?1), last_at=max(coalesce(last_at,0),?1), waiting_since=NULL, unread=0, needs_human=0 WHERE id=?2", [at, id])?;
    advance(c, id, "contatado")?;
    let s = settings(c);
    c.execute("UPDATE followups SET status='cancelado' WHERE lead_id=? AND auto=1 AND status='pendente'", [id])?;
    let sent = count(c, "SELECT count(*) FROM messages WHERE lead_id=?1 AND kind='followup' AND sent_at > coalesce((SELECT max(created_at) FROM messages WHERE lead_id=?1 AND dir='in'),0)", [id])?;
    let l = lead(c, id)?;
    if matches!(kind, "abordagem" | "followup") && sent < s.followup_max && !l.opt_out && l.stage != "ganho" && l.stage != "perdido" {
        c.execute("INSERT INTO followups(lead_id,due_at,note,auto,created_at) VALUES(?,?,?,1,?)",
            params![id, at + s.followup_days * 86_400_000, format!("Retomada {} de {}", sent + 1, s.followup_max), at])?;
    }
    Ok(())
}
/// Chegou mensagem: etapa, espera, descadastro e retornos automáticos.
pub fn after_received(c: &Connection, id: i64, text: &str, at: i64) -> Res<()> {
    let l = lead(c, id)?;
    c.execute("UPDATE leads SET first_in_at=coalesce(first_in_at,?1), last_at=max(coalesce(last_at,0),?1), unread=unread+1, waiting_since=coalesce(waiting_since,?1), list_status='aprovado' WHERE id=?2", [at, id])?;
    c.execute("UPDATE followups SET status='cancelado' WHERE lead_id=? AND auto=1 AND status='pendente'", [id])?;
    c.execute("DELETE FROM messages WHERE lead_id=? AND (status='rascunho' OR (status='fila' AND kind IN ('abordagem','followup')))", [id])?;
    if l.first_out_at.is_some() { advance(c, id, "respondeu")?; }
    if is_opt_out(text) { opt_out(c, id)?; }
    Ok(())
}
pub fn opt_out(c: &Connection, id: i64) -> Res<()> {
    c.execute("UPDATE leads SET opt_out=1, ai_on=0, waiting_since=NULL WHERE id=?", [id])?;
    c.execute("DELETE FROM messages WHERE lead_id=? AND status IN ('rascunho','fila')", [id])?;
    c.execute("UPDATE followups SET status='cancelado' WHERE lead_id=? AND status='pendente'", [id])?;
    log(c, "descadastro", "Pediu para não receber mensagens", Some(id))
}

/// Encontra o lead desta conversa ou cria um novo (captação pelo WhatsApp).
pub fn lead_for_chat(c: &Connection, jid: &str, phone: Option<&str>, name: &str, first_text: &str) -> Res<Lead> {
    let mut found = match phone { Some(p) => find_by_phone(c, p)?, None => None };
    if found.is_none() { found = one(c, "SELECT * FROM leads WHERE jid=?", [jid])?; }
    if let Some(l) = found {
        // O WhatsApp pode trocar o endereço da conversa: fica valendo o mais recente.
        c.execute("UPDATE OR IGNORE leads SET jid=? WHERE id=?", params![jid, l.id])?;
        if let (None, Some(p)) = (&l.phone, phone) { c.execute("UPDATE OR IGNORE leads SET phone=?, phone_key=? WHERE id=?", params![p, phone_key(p), l.id])?; }
        return lead(c, l.id);
    }
    let shown = if !name.is_empty() { name.to_string() } else { phone.map(show_phone).unwrap_or_else(|| "Contato sem número".into()) };
    let source = capture_origin(first_text).unwrap_or_else(|| "whatsapp".into());
    c.execute("INSERT INTO leads(name,phone,phone_key,jid,source,created_at) VALUES(?,?,?,?,?,?)", params![shown, phone, phone.map(phone_key), jid, source, now()])?;
    let id = c.last_insert_rowid();
    rescore(c, id)?;
    log(c, "lead_criado", "Chegou pelo WhatsApp", Some(id))?;
    lead(c, id)
}

#[derive(Default)]
pub struct Inbound { pub wa_id: String, pub me: bool, pub kind: String, pub body: String, pub media: Option<String>, pub mime: Option<String>, pub filename: Option<String>, pub quoted: Option<String>, pub at: i64 }
/// Registra uma mensagem vinda do WhatsApp. false se ela já estava registrada.
pub fn record(c: &Connection, lead_id: i64, m: &Inbound) -> Res<bool> {
    let quoted: Option<i64> = match &m.quoted { Some(q) => val(c, "SELECT id FROM messages WHERE wa_id=?", [q])?, None => None };
    let n = c.execute("INSERT OR IGNORE INTO messages(lead_id,wa_id,dir,type,body,media,mime,filename,quoted_id,status,author,created_at,sent_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
        params![lead_id, m.wa_id, if m.me { "out" } else { "in" }, m.kind, m.body, m.media, m.mime, m.filename, quoted,
            if m.me { "enviada" } else { "recebida" }, if m.me { "celular" } else { "lead" }, m.at, m.me.then_some(m.at)])?;
    if n == 0 { return Ok(false); }
    if m.me { drop_drafts(c, lead_id)?; after_sent(c, lead_id, "resposta", m.at)?; } else { after_received(c, lead_id, &m.body, m.at)?; }
    Ok(true)
}
/// Atualiza enviada → entregue → lida, sem voltar atrás.
pub fn set_status(c: &Connection, wa_id: &str, st: &str) -> Res<()> {
    const ORDER: [&str; 5] = ["falhou", "enviando", "enviada", "entregue", "lida"];
    let rank = |s: &str| ORDER.iter().position(|x| *x == s).unwrap_or(0);
    let Some(m) = one::<Msg>(c, "SELECT * FROM messages WHERE wa_id=? AND dir='out'", [wa_id])? else { return Ok(()) };
    if st != "falhou" && rank(st) <= rank(&m.status) || st == "falhou" && rank(&m.status) > 2 { return Ok(()); }
    c.execute("UPDATE messages SET status=?, error=? WHERE id=?", params![st, (st == "falhou").then_some("O WhatsApp recusou a mensagem."), m.id])?;
    Ok(())
}
pub fn history(c: &Connection, id: i64, limit: i64) -> Res<Vec<Msg>> {
    all(c, "SELECT * FROM (SELECT * FROM messages WHERE lead_id=? AND status<>'rascunho' ORDER BY id DESC LIMIT ?) ORDER BY created_at, id", [id, limit])
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn mem() -> Connection { open(std::path::Path::new(":memory:")).unwrap() }
    fn inbound(id: &str, body: &str, at: i64) -> Inbound { Inbound { wa_id: id.into(), kind: "text".into(), body: body.into(), at, ..Default::default() } }

    #[test] fn captacao_e_duplicados() {
        let c = mem();
        let l = lead_for_chat(&c, "1@lid", Some("5583999991234"), "Ana", "Olá! Vim pelo Instagram e quero saber mais.").unwrap();
        assert_eq!((l.source.as_str(), l.stage.as_str()), ("Instagram", "novo"));
        assert_eq!(lead_for_chat(&c, "558399991234@s.whatsapp.net", Some("558399991234"), "Ana", "").unwrap().id, l.id, "nono dígito não duplica");
        assert!(record(&c, l.id, &inbound("A", "oi", 1000)).unwrap());
        assert!(!record(&c, l.id, &inbound("A", "oi", 1000)).unwrap());
        assert_eq!(lead(&c, l.id).unwrap().unread, 1);
        assert!(create_lead(&c, &NewLead { name: "Outra".into(), phone: Some("5583999991234".into()), ..Default::default() }).unwrap().is_none());
    }
    #[test] fn resposta_cancela_retomada_e_avanca() {
        let c = mem();
        let id = create_lead(&c, &NewLead { name: "Bar".into(), phone: Some("5583988887777".into()), ..Default::default() }).unwrap().unwrap();
        after_sent(&c, id, "abordagem", 1000).unwrap();
        assert_eq!(lead(&c, id).unwrap().stage, "contatado");
        assert_eq!(count(&c, "SELECT count(*) FROM followups WHERE status='pendente'", []).unwrap(), 1);
        queue_message(&c, &Out { lead_id: id, body: "x", kind: "followup", ..Default::default() }).unwrap();
        record(&c, id, &inbound("B", "tenho interesse", 2000)).unwrap();
        assert_eq!(lead(&c, id).unwrap().stage, "respondeu");
        assert_eq!(count(&c, "SELECT count(*) FROM followups WHERE status='pendente'", []).unwrap(), 0);
        assert_eq!(count(&c, "SELECT count(*) FROM messages WHERE status='fila'", []).unwrap(), 0);
        set_stage(&c, id, "ganho", "").unwrap();
        advance(&c, id, "qualificado").unwrap();
        assert_eq!(lead(&c, id).unwrap().stage, "ganho", "lead encerrado não é reaberto");
    }
    #[test] fn descadastro_limpa_tudo() {
        let c = mem();
        let id = create_lead(&c, &NewLead { name: "Bar".into(), phone: Some("5583988887777".into()), ..Default::default() }).unwrap().unwrap();
        queue_message(&c, &Out { lead_id: id, body: "x", kind: "resposta", ..Default::default() }).unwrap();
        record(&c, id, &inbound("C", "Não me mande mais mensagens", 2000)).unwrap();
        let l = lead(&c, id).unwrap();
        assert!(l.opt_out && !l.ai_on && l.waiting_since.is_none());
        assert_eq!(count(&c, "SELECT count(*) FROM messages WHERE status='fila'", []).unwrap(), 0);
    }
    #[test] fn retomadas_tem_limite() {
        let c = mem();
        let id = create_lead(&c, &NewLead { name: "Bar".into(), ..Default::default() }).unwrap().unwrap();
        for (i, k) in ["abordagem", "followup", "followup"].iter().enumerate() {
            let m = queue_message(&c, &Out { lead_id: id, body: "x", kind: k, ..Default::default() }).unwrap();
            c.execute("UPDATE messages SET status='enviada', sent_at=? WHERE id=?", [1000 + i as i64, m]).unwrap();
            after_sent(&c, id, k, 1000 + i as i64).unwrap();
        }
        assert_eq!(count(&c, "SELECT count(*) FROM followups WHERE status='pendente'", []).unwrap(), 0);
        assert_eq!(count(&c, "SELECT count(*) FROM followups", []).unwrap(), 2);
    }
    #[test] fn status_nao_volta() {
        let c = mem();
        let id = create_lead(&c, &NewLead { name: "Bar".into(), ..Default::default() }).unwrap().unwrap();
        let m = queue_message(&c, &Out { lead_id: id, body: "x", kind: "resposta", ..Default::default() }).unwrap();
        c.execute("UPDATE messages SET wa_id='W', status='enviando' WHERE id=?", [m]).unwrap();
        for s in ["lida", "entregue", "enviada", "falhou"] { set_status(&c, "W", s).unwrap(); }
        assert_eq!(history(&c, id, 5).unwrap()[0].status, "lida");
    }
}
