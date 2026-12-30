//! Busca de empresas: OpenStreetMap (gratuita) ou Google Places (com chave).
use crate::{db::Res, rules::normalize_phone};
use anyhow::{anyhow, bail};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct Found { pub reference: String, pub name: String, pub phone: Option<String>, pub address: String, pub website: String, pub email: String, pub instagram: String }

pub const SEGMENTS: [(&str, &str, &[&str]); 13] = [
    ("alimentacao", "Restaurantes e cafés", &[r#"["amenity"~"^(restaurant|cafe|bar|fast_food|ice_cream)$"]"#]),
    ("saude", "Clínicas e consultórios", &[r#"["amenity"~"^(clinic|doctors|dentist|veterinary)$"]"#, r#"["healthcare"]["healthcare"!="pharmacy"]"#]),
    ("beleza", "Salões e estética", &[r#"["shop"~"^(hairdresser|beauty|cosmetics|massage)$"]"#]),
    ("fitness", "Academias e esportes", &[r#"["leisure"~"^(fitness_centre|sports_centre)$"]"#]),
    ("moda", "Moda e acessórios", &[r#"["shop"~"^(clothes|shoes|jewelry|bag|boutique|fashion_accessories|optician)$"]"#]),
    ("casa", "Móveis e construção", &[r#"["shop"~"^(furniture|kitchen|interior_decoration|hardware|doityourself|paint|lighting)$"]"#]),
    ("auto", "Automotivo", &[r#"["shop"~"^(car|car_repair|car_parts|motorcycle|tyres)$"]"#, r#"["amenity"="car_wash"]"#]),
    ("mercado", "Mercados e padarias", &[r#"["shop"~"^(supermarket|convenience|bakery|butcher|greengrocer)$"]"#]),
    ("educacao", "Escolas e cursos", &[r#"["amenity"~"^(school|language_school|college|kindergarten|driving_school)$"]"#]),
    ("hotelaria", "Hotéis e pousadas", &[r#"["tourism"~"^(hotel|guest_house|hostel|apartment)$"]"#]),
    ("profissionais", "Escritórios e serviços", &[r#"["office"~"^(lawyer|accountant|architect|consulting|insurance|advertising_agency|company|it)$"]"#]),
    ("imobiliaria", "Imobiliárias", &[r#"["office"="estate_agent"]"#, r#"["shop"="estate_agent"]"#]),
    ("pet", "Pet shops", &[r#"["shop"~"^(pet|pet_grooming)$"]"#]),
];
pub fn segment_name(id: &str) -> &str { SEGMENTS.iter().find(|s| s.0 == id).map_or(id, |s| s.1) }
pub const UFS: [&str; 27] = ["AC","AL","AP","AM","BA","CE","DF","ES","GO","MA","MT","MS","MG","PA","PB","PR","PE","PI","RJ","RN","RS","RO","RR","SC","SP","SE","TO"];

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(45))).user_agent("zap-connection-crm/0.1").http_status_as_error(false).build().into()
}
fn read(what: &str, r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Res<Value> {
    let mut r = r.map_err(|_| anyhow!("{what} não respondeu. Tente de novo em um minuto."))?;
    match r.status().as_u16() {
        200 => r.body_mut().with_config().limit(60 << 20).read_json().map_err(|_| anyhow!("{what} devolveu uma resposta incompleta. Tente de novo.")),
        429 | 504 => bail!("{what} está sobrecarregado agora. Tente de novo em um minuto."),
        s => bail!("{what} recusou a busca (código {s})."),
    }
}

pub fn from_osm(e: &Value) -> Option<Found> {
    let t = |k: &str| e["tags"][k].as_str().unwrap_or("").trim().to_string();
    let first = |ks: &[&str]| ks.iter().map(|k| t(k)).find(|v| !v.is_empty()).unwrap_or_default();
    let name = t("name");
    if name.is_empty() { return None; }
    Some(Found {
        reference: format!("osm:{}/{}", e["type"].as_str()?, e["id"]), name: name.chars().take(160).collect(),
        phone: ["contact:whatsapp", "contact:mobile", "mobile", "phone", "contact:phone"].iter().find_map(|k| normalize_phone(&t(k))),
        address: ["addr:street", "addr:housenumber", "addr:suburb"].iter().map(|k| t(k)).filter(|v| !v.is_empty()).collect::<Vec<_>>().join(", "),
        website: first(&["website", "contact:website", "url"]), email: first(&["email", "contact:email"]), instagram: first(&["contact:instagram", "instagram"]),
    })
}
fn osm(segment: &str, city: &str, uf: &str) -> Res<Vec<Found>> {
    let seg = SEGMENTS.iter().find(|s| s.0 == segment).ok_or_else(|| anyhow!("Escolha um segmento."))?;
    let a = agent();
    let places = read("O mapa", a.get("https://nominatim.openstreetmap.org/search")
        .query("format", "json").query("limit", "5").query("countrycodes", "br").query("city", city).query("state", uf).call())?;
    let rel = places.as_array().and_then(|l| l.iter().find(|x| x["osm_type"] == "relation" && x["type"] == "administrative"))
        .and_then(|x| x["osm_id"].as_i64()).ok_or_else(|| anyhow!("Cidade \"{city} / {uf}\" não encontrada. Confira o nome."))?;
    let parts: String = seg.2.iter().map(|f| format!("nwr{f}(area.a);")).collect();
    let q = format!("[out:json][timeout:30];area({})->.a;({parts});out center tags 3000;", 3_600_000_000i64 + rel);
    let r = read("O OpenStreetMap", a.post("https://overpass-api.de/api/interpreter").send_form([("data", q.as_str())]))?;
    Ok(r["elements"].as_array().map(|l| l.iter().filter_map(from_osm).collect()).unwrap_or_default())
}
fn google(key: &str, segment: &str, city: &str, uf: &str, icp: &str) -> Res<Vec<Found>> {
    let (a, mut out, mut token) = (agent(), vec![], Value::Null);
    let what: String = if icp.trim().is_empty() { segment_name(segment).into() } else { icp.chars().take(80).collect() };
    loop {
        let mut body = json!({"textQuery": format!("{what} em {city} {uf}"), "languageCode": "pt-BR", "regionCode": "BR", "pageSize": 20});
        if token.is_string() { body["pageToken"] = token; }
        let r = read("O Google Places", a.post("https://places.googleapis.com/v1/places:searchText").header("X-Goog-Api-Key", key)
            .header("X-Goog-FieldMask", "nextPageToken,places.id,places.displayName,places.nationalPhoneNumber,places.formattedAddress,places.websiteUri,places.businessStatus").send_json(&body))?;
        for p in r["places"].as_array().unwrap_or(&vec![]) {
            let s = |v: &Value| v.as_str().unwrap_or("").to_string();
            if p["businessStatus"].as_str().is_some_and(|b| b != "OPERATIONAL") || s(&p["displayName"]["text"]).is_empty() { continue; }
            let site = s(&p["websiteUri"]);
            let ig = site.to_lowercase().contains("instagram.com");
            out.push(Found { reference: format!("google:{}", s(&p["id"])), name: s(&p["displayName"]["text"]), phone: normalize_phone(&s(&p["nationalPhoneNumber"])),
                address: s(&p["formattedAddress"]), email: String::new(), website: if ig { String::new() } else { site.clone() }, instagram: if ig { site } else { String::new() } });
        }
        token = r["nextPageToken"].clone();
        if !token.is_string() || out.len() >= 60 { return Ok(out); }
    }
}
pub fn search(google_key: Option<&str>, segment: &str, city: &str, uf: &str, icp: &str) -> Res<Vec<Found>> {
    match google_key { Some(k) => google(k, segment, city, uf, icp), None => osm(segment, city, uf) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn osm_vira_lead() {
        let f = from_osm(&json!({"type":"node","id":7,"tags":{"name":"Clínica","phone":"+55 83 3222-1000","contact:whatsapp":"83 99999-1234","addr:street":"Rua A","addr:housenumber":"10","website":"x.com"}})).unwrap();
        assert_eq!((f.reference.as_str(), f.phone.as_deref(), f.address.as_str()), ("osm:node/7", Some("5583999991234"), "Rua A, 10"));
        assert!(from_osm(&json!({"type":"node","id":7,"tags":{}})).is_none());
    }
    /// Usa a internet: `cargo test -- --ignored`
    #[test] #[ignore] fn busca_real() {
        let f = search(None, "hotelaria", "João Pessoa", "PB", "").unwrap();
        println!("{} empresas, {} com telefone", f.len(), f.iter().filter(|x| x.phone.is_some()).count());
        assert!(f.len() > 20);
    }
}
