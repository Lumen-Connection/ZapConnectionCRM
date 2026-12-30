//! Demonstração (`zap-connection --demo`): dados fictícios em memória e WhatsApp simulado.
use crate::{crm::*, db::*};
use rusqlite::{Connection, params};

pub fn fill(c: &Connection) -> Res<()> {
    let (min, day) = (60_000i64, 86_400_000i64);
    let n = now();
    save_settings(c, &Settings { ready: true, company: "Lumen Connection".into(), hour_start: 0, hour_end: 24, weekends: true, min_interval_sec: 30, ..settings(c) })?;
    c.execute("INSERT INTO campaigns(name,segment,city,uf,quantity,icp,signal,template,created_at) VALUES('Clínicas de João Pessoa','saude','João Pessoa','PB',50,'Clínicas pequenas que agendam por telefone','sem_site','Olá! Aqui é da Lumen Connection. Encontrei a {empresa} em {cidade}. Vocês já têm agendamento online? Se preferir não receber mensagens, é só avisar.',?)", [n - 9 * day])?;
    let camp = c.last_insert_rowid();
    let mut k = 0;
    type M<'a> = (&'a str, i64, &'a str);
    let mut add = |name: &str, stage: &str, value: i64, src: &str, extra: &[(&str, &str)], msgs: &[M], waiting: bool| -> Res<i64> {
        k += 1;
        let id = create_lead(c, &NewLead { name: name.into(), phone: Some(format!("5583900001{:03}", 100 + k)), city: "João Pessoa".into(), source: src.into(), campaign_id: (src == "osm").then_some(camp),
            segment: if src == "osm" { "saude".into() } else { String::new() }, address: if src == "osm" { "Endereço fictício".into() } else { String::new() }, pending: msgs.is_empty(), ..Default::default() })?.unwrap_or(0);
        for (col, v) in extra { c.execute(&format!("UPDATE leads SET {col}=? WHERE id=?"), params![v, id])?; }
        for (i, (dir, ago, body)) in msgs.iter().enumerate() {
            let (d, st, au) = match *dir { "in" => ("in", "recebida", "lead"), "ia" => ("out", "rascunho", "ia"), _ => ("out", "lida", "usuario") };
            c.execute("INSERT INTO messages(lead_id,wa_id,dir,kind,body,status,author,created_at,sent_at) VALUES(?,?,?,?,?,?,?,?,?)", params![id, (*dir != "ia").then(|| format!("demo{id}-{i}")), d, if i == 0 && d == "out" { "abordagem" } else { "resposta" }, body, st, au, n - ago * min, (st == "lida").then_some(n - ago * min)])?;
        }
        let when = |d: &str| msgs.iter().find(|m| m.0 == d).map(|m| n - m.1 * min);
        let last = msgs.iter().filter(|m| m.0 != "ia").map(|m| n - m.1 * min).max();
        c.execute("UPDATE leads SET stage=?, value=?, first_out_at=?, first_in_at=?, last_at=?, waiting_since=?, unread=? WHERE id=?", params![stage, value * 100, when("out"), when("in"), last, if waiting { last } else { None }, waiting as i64, id])?;
        if stage != "novo" { log(c, "etapa", crate::rules::stage_name(stage), Some(id))?; }
        rescore(c, id)?;
        Ok(id)
    };
    let a = add("Clínica Aurora", "proposta", 8900, "osm", &[("temperature", "quente"), ("contact_name", "Renata"), ("need", "Site com agendamento online"), ("budget", "Até 10 mil"), ("urgency", "Antes de março"), ("next_step", "Enviar proposta revisada")], &[
        ("out", 2900, "Olá! Aqui é da Lumen Connection. Encontrei a Clínica Aurora pesquisando clínicas em João Pessoa. Vocês já têm agendamento online? Se preferir não receber mensagens, é só avisar."),
        ("in", 2840, "Oi! Ainda não, hoje é tudo por telefone e a recepção não dá conta"), ("out", 2830, "Entendi. A gente cria o site já com agenda e confirmação pelo WhatsApp. Posso mostrar um exemplo?"),
        ("in", 2822, "Pode sim! Quero ver"), ("out", 190, "Renata, ajustei a proposta com o módulo de lembretes que você pediu."), ("in", 7, "Recebi! Dá para parcelar em 3 vezes?"),
        ("ia", 6, "Oi, Renata! Vou confirmar o parcelamento com a equipe e já te respondo. Além dos lembretes, tem mais algum ponto da proposta que você queira ajustar?")], true)?;
    add("Odonto Farol", "respondeu", 4200, "osm", &[("temperature", "morno"), ("need", "Identidade visual nova")], &[("out", 1500, "Olá! Aqui é da Lumen Connection. Vocês já têm agendamento online?"), ("in", 24, "Temos, mas queremos mudar a marca. Vocês fazem isso?")], true)?;
    add("Studio Maré Pilates", "novo", 0, "Instagram", &[], &[("in", 82, "Olá! Vim pelo Instagram e quero saber mais. Fazem vídeo institucional?")], true)?;
    add("Pousada Ponta Verde", "qualificado", 12500, "Site", &[("temperature", "quente"), ("need", "Site com reservas"), ("needs_human", "1")], &[("in", 640, "Olá! Vim pelo Site e quero saber mais."), ("out", 600, "Oi! Obrigado pelo contato. Quantos quartos vocês têm?"), ("in", 410, "São 14. Queria falar com alguém por telefone, pode ser?")], true)?;
    let r = add("Mercadinho São José", "reuniao", 6800, "whatsapp", &[("temperature", "quente"), ("need", "Sistema de pedidos pelo WhatsApp")], &[("in", 3100, "Quanto custa um sistema de pedidos?"), ("out", 3000, "Depende do volume. Podemos conversar 30 minutos?"), ("in", 2990, "Pode ser amanhã às 10h"), ("out", 2980, "Fechado, está na agenda.")], false)?;
    add("Vet Amigo Fiel", "contatado", 0, "osm", &[], &[("out", 1440, "Olá! Aqui é da Lumen Connection. Vocês já têm agendamento online? Se preferir não receber mensagens, é só avisar.")], false)?;
    add("Café do Porto", "ganho", 5400, "whatsapp", &[("need", "Vídeos para redes sociais")], &[("in", 9000, "Vamos fechar!"), ("out", 8900, "Que ótima notícia! Já envio o contrato.")], false)?;
    add("Clínica Horizonte", "perdido", 3000, "osm", &[("lost_reason", "Sem orçamento")], &[("out", 9000, "Olá! Vocês já têm agendamento online?"), ("in", 8000, "Agora não temos verba, obrigado")], false)?;
    for x in ["Clínica Vida Plena", "Dra. Lúcia Dermatologia", "Centro Médico Tambaú"] { add(x, "novo", 0, "osm", &[], &[], false)?; }
    let ten = crate::ui::kit::in_days(1, 10);
    c.execute("INSERT INTO meetings(lead_id,title,starts_at,minutes,place,created_at) VALUES(?,'Conversa sobre o sistema',?,30,'Google Meet',?)", [r, ten, n])?;
    c.execute("INSERT INTO meetings(lead_id,title,starts_at,minutes,place,status,created_at) VALUES(?,'Apresentação da proposta',?,45,'Google Meet','realizada',?)", [a, ten - 2 * day, n - 3 * day])?;
    c.execute("INSERT INTO followups(lead_id,due_at,note,created_at) VALUES(?,?,'Confirmar parcelamento com o financeiro',?)", [a, n - 30 * min, n])?;
    Ok(())
}
