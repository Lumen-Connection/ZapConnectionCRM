//! Regras puras do CRM: telefone, pontuação, descadastro, modelos e CSV.

pub const STAGES: [(&str, &str); 8] = [
    ("novo", "Novo"), ("contatado", "Contatado"), ("respondeu", "Respondeu"), ("qualificado", "Qualificado"),
    ("reuniao", "Reunião"), ("proposta", "Proposta"), ("ganho", "Ganho"), ("perdido", "Perdido"),
];
pub fn stage_index(id: &str) -> usize { STAGES.iter().position(|s| s.0 == id).unwrap_or(0) }
pub fn stage_name(id: &str) -> &'static str { STAGES[stage_index(id)].1 }

/// Normaliza telefones brasileiros para 55 + DDD + número. None se não parecer um telefone.
pub fn normalize_phone(raw: &str) -> Option<String> {
    let first = raw.split([';', ',', '/']).next()?.split(" ou ").next()?;
    let intl = first.trim().starts_with('+');
    let digits: String = first.chars().filter(char::is_ascii_digit).collect();
    let mut d = digits.trim_start_matches('0').to_string();
    if intl && !d.starts_with("55") { return (8..=15).contains(&d.len()).then_some(d); }
    if d.len() == 10 || d.len() == 11 { d = format!("55{d}"); }
    (d.starts_with("55") && (d.len() == 12 || d.len() == 13)).then_some(d)
}
fn mobile_tail(p: &str) -> Option<&str> {
    let rest = p.strip_prefix("55")?.get(2..)?;
    let tail = if rest.len() == 9 { rest.strip_prefix('9')? } else { rest };
    (tail.len() == 8 && matches!(tail.as_bytes()[0], b'6'..=b'9')).then_some(tail)
}
pub fn is_mobile(p: &str) -> bool { mobile_tail(p).is_some() }
/// O mesmo contato com ou sem o nono dígito gera a mesma chave.
pub fn phone_key(p: &str) -> String {
    match mobile_tail(p) { Some(t) => format!("55{}{t}", &p[2..4]), None => p.to_string() }
}
pub fn show_phone(p: &str) -> String {
    match p.strip_prefix("55") {
        Some(r) if r.len() == 11 => format!("({}) {}-{}", &r[..2], &r[2..7], &r[7..]),
        Some(r) if r.len() == 10 => format!("({}) {}-{}", &r[..2], &r[2..6], &r[6..]),
        _ => format!("+{p}"),
    }
}

/// Minúsculas e sem acentos, para comparar textos.
pub fn plain(s: &str) -> String {
    s.to_lowercase().chars().filter_map(|c| Some(match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a', 'é' | 'ê' | 'è' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o', 'ú' | 'ù' | 'û' | 'ü' => 'u', 'ç' => 'c',
        '\u{300}'..='\u{36f}' => return None, c => c,
    })).collect()
}

/// A pessoa pediu para não receber mais mensagens?
pub fn is_opt_out(text: &str) -> bool {
    let t = plain(text);
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if matches!(words.as_slice(), ["sair" | "parar" | "pare" | "stop" | "remover" | "descadastrar"] | ["cancelar", "inscricao"]) { return true; }
    let j = format!(" {} ", words.join(" "));
    let has = |list: &[&str]| list.iter().any(|p| j.contains(&format!(" {p} ")));
    if has(&["nao mande mais", "nao mandem mais", "nao me mande mais", "nao me mandem mais", "nao envie mais", "nao enviem mais", "nao me envie mais", "nao me enviem mais"]) { return true; }
    for v in ["tira", "tire", "remove", "remova"] {
        for o in ["meu numero", "o meu numero", "meu contato", "o meu contato", "da lista", "me da lista"] {
            if has(&[&format!("{v} {o}")]) { return true; }
        }
    }
    for pre in ["nao quero receber", "nao quero mais receber", "nao quero receber mais"] {
        if (pre != "nao quero receber" && j.ends_with(&format!(" {pre} "))) || ["mensagem", "mensagens", "mais mensagem", "mais mensagens", "contato", "contatos", "nada", "propaganda", "propagandas"].iter().any(|o| has(&[&format!("{pre} {o}")])) { return true; }
    }
    false
}

/// Pontuação de 0 a 100 só com dados existentes; cada ponto tem um motivo visível.
pub fn score(phone: Option<&str>, website: &str, instagram: &str, address: &str, contact: &str, signal: &str) -> (i64, Vec<(String, i64)>) {
    let mut r = vec![match phone {
        None => ("Sem telefone: precisa ser encontrado", 0),
        Some(p) if is_mobile(p) => ("Celular, provável WhatsApp", 40),
        _ => ("Telefone fixo, WhatsApp a verificar", 15),
    }];
    r.push(match (signal, website.is_empty()) {
        ("sem_site", true) => ("Site não encontrado: possível necessidade", 30), ("sem_site", false) => ("Já tem site", 5),
        ("com_site", false) => ("Tem site, presença digital ativa", 30), ("com_site", true) => ("Site não encontrado", 0),
        _ => ("Site não altera a prioridade desta campanha", 15),
    });
    r.push(if instagram.is_empty() { ("Rede social a verificar", 0) } else { ("Rede social encontrada", 10) });
    r.push(if address.is_empty() { ("Endereço a verificar", 0) } else { ("Endereço confirmado na fonte", 10) });
    r.push(if contact.is_empty() { ("Decisor a identificar", 0) } else { ("Decisor identificado", 10) });
    (r.iter().map(|x| x.1).sum(), r.into_iter().map(|(a, b)| (a.to_string(), b)).collect())
}

pub fn fill_template(t: &str, company: &str, contact: &str, city: &str) -> String {
    let mut s = t.replace("{empresa}", company).replace("{contato}", contact).replace("{cidade}", city);
    for p in [',', '.', '!', '?'] { while s.contains(&format!(" {p}")) { s = s.replace(&format!(" {p}"), &p.to_string()); } }
    while s.contains("  ") { s = s.replace("  ", " "); }
    s.trim().to_string()
}

/// Origem escrita pelo link de captação: "Olá! Vim pelo Instagram e quero saber mais."
pub fn capture_origin(text: &str) -> Option<String> {
    let at = text.to_lowercase().find("vim pelo ")? + "vim pelo ".len();
    let rest = text.get(at..)?;
    let end = rest.find(" e quero saber mais")?;
    let o = rest[..end].trim();
    (!o.is_empty() && o.chars().count() <= 40).then(|| o.to_string())
}

/// CSV com vírgula ou ponto e vírgula, aspas e cabeçalho em português. Devolve (coluna, valor) por linha.
pub fn parse_csv(text: &str) -> Vec<Vec<(String, String)>> {
    let src = text.trim_start_matches('\u{feff}');
    let head = src.lines().next().unwrap_or("");
    let sep = if head.contains(';') && head.matches(';').count() >= head.matches(',').count() { ';' } else { ',' };
    let (mut rows, mut cur, mut q) = (vec![vec![]], String::new(), false);
    let mut it = src.chars().peekable();
    while let Some(c) = it.next() {
        if q {
            if c != '"' { cur.push(c) } else if it.peek() == Some(&'"') { cur.push('"'); it.next(); } else { q = false }
        } else if c == '"' { q = true }
        else if c == sep { rows.last_mut().unwrap().push(std::mem::take(&mut cur)) }
        else if c == '\n' { rows.last_mut().unwrap().push(std::mem::take(&mut cur)); rows.push(vec![]) }
        else if c != '\r' { cur.push(c) }
    }
    rows.last_mut().unwrap().push(cur);
    let cols: Vec<String> = rows.remove(0).iter().map(|c| plain(c.trim())).collect();
    rows.into_iter().filter(|r| r.iter().any(|c| !c.trim().is_empty()))
        .map(|r| cols.iter().enumerate().map(|(i, c)| (c.clone(), r.get(i).map_or("", |v| v.trim()).to_string())).collect()).collect()
}
/// "8.900,50" ou "8900" em centavos.
pub fn parse_money(s: &str) -> Option<i64> {
    let c: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.')).collect();
    let c = if c.contains(',') { c.replace('.', "").replace(',', ".") }
        else if c.rsplit('.').next().is_some_and(|t| t.len() == 3) { c.replace('.', "") } else { c };
    if c.is_empty() { return s.trim().is_empty().then_some(0); }
    c.parse::<f64>().ok().filter(|v| *v < 1e12).map(|v| (v * 100.0).round() as i64)
}
pub fn money(cents: i64) -> String {
    let n = (cents / 100).to_string();
    let mut out = String::new();
    for (i, c) in n.chars().enumerate() { if i > 0 && (n.len() - i).is_multiple_of(3) { out.push('.'); } out.push(c); }
    if cents % 100 != 0 { out += &format!(",{:02}", cents % 100); }
    format!("R$ {out}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn telefones() {
        assert_eq!(normalize_phone("(83) 99999-1234").as_deref(), Some("5583999991234"));
        assert_eq!(normalize_phone("+55 83 3222-1000; 83 9").as_deref(), Some("558332221000"));
        assert_eq!(normalize_phone("083 98888-0000 ou 3222").as_deref(), Some("5583988880000"));
        assert_eq!(normalize_phone("+1 415 555 0100").as_deref(), Some("14155550100"));
        assert_eq!(normalize_phone("123"), None);
        assert_eq!(phone_key("5583999991234"), phone_key("558399991234"));
        assert!(is_mobile("5583999991234") && !is_mobile("558332221000"));
        assert_eq!(show_phone("5583999991234"), "(83) 99999-1234");
    }
    #[test] fn descadastro() {
        for t in ["SAIR", "Parar.", "não me mande mais mensagens", "Tire o meu número por favor", "me tira da lista", "Não quero mais receber", "não quero receber nada", "nao quero receber mais mensagens"] { assert!(is_opt_out(t), "{t}"); }
        for t in ["vou sair agora, falo depois", "não quero receber só site, quero app também", "Pode parar em 3 parcelas?", "quero receber mais mensagens"] { assert!(!is_opt_out(t), "{t}"); }
    }
    #[test] fn pontos() {
        let (s, r) = score(Some("5583999991234"), "", "@x", "Rua A", "Ana", "sem_site");
        assert_eq!((s, r.len()), (100, 5));
        assert_eq!(score(None, "x", "", "", "", "sem_site").0, 5);
    }
    #[test] fn textos() {
        assert_eq!(fill_template("Oi {contato}, tudo bem na {empresa}?", "Aurora", "", ""), "Oi, tudo bem na Aurora?");
        assert_eq!(capture_origin("Olá! Vim pelo Instagram e quero saber mais.").as_deref(), Some("Instagram"));
        assert_eq!(capture_origin("Vim pelo caminho mais longo"), None);
        assert_eq!(parse_money("R$ 8.900,50"), Some(890050));
        assert_eq!(parse_money("8900"), Some(890000));
        assert_eq!(parse_money("1.250"), Some(125000));
        assert_eq!(money(890000), "R$ 8.900");
        assert_eq!(money(123456789), "R$ 1.234.567,89");
    }
    #[test] fn csv() {
        let r = parse_csv("\u{feff}Empresa;Telefone;Observação\r\n\"Bar; do \"\"Zé\"\"\";83 99999-1234;\r\n;;\r\n");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0][0], ("empresa".into(), "Bar; do \"Zé\"".into()));
        assert_eq!(r[0][2].0, "observacao");
    }
}
