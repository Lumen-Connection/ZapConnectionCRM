//! Todos os leads: busca, importação e exportação em planilha.
use super::{chats::source_name, *};
use crate::{rules::*, search::segment_name};
use eframe::egui::pos2;

#[derive(Default)]
pub struct State { query: String, stage: String }

impl App {
    pub fn leads_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        full(ui, &t, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.leads.query).hint_text(format!("{}  Nome, telefone, cidade ou origem", icons::SEARCH)).desired_width(300.0).margin(Margin::symmetric(12, 8)));
                egui::ComboBox::from_id_salt("etapa").selected_text(if self.leads.stage.is_empty() { "Todas as etapas" } else { stage_name(&self.leads.stage) }).width(150.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.leads.stage, String::new(), "Todas as etapas");
                    for (s, n) in STAGES { ui.selectable_value(&mut self.leads.stage, s.into(), n); }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, &t, &format!("{}  Exportar", icons::DOWNLOAD), !self.data.leads.is_empty()) { export(&self.core, &self.data.leads); }
                    if btn(ui, &t, &format!("{}  Importar planilha", icons::UPLOAD), true) { import(&self.core, None); }
                });
            });
            let q = plain(self.leads.query.trim());
            let dq: String = q.chars().filter(char::is_ascii_digit).collect();
            let rows: Vec<&Lead> = self.data.leads.iter().filter(|l| self.leads.stage.is_empty() || l.stage == self.leads.stage)
                .filter(|l| q.is_empty() || [&l.name, &l.contact_name, &l.city, &l.source, &l.need].iter().any(|v| plain(v).contains(&q)) || (dq.len() > 3 && l.phone.as_ref().is_some_and(|p| p.contains(&dq)))).collect();
            ui.add_space(2.0);
            if rows.is_empty() { empty(ui, &t, icons::BUILDING_2, if self.data.leads.is_empty() { "Nenhum lead ainda. Crie uma campanha, importe uma planilha ou conecte o WhatsApp." } else { "Nada encontrado com esses filtros." }); return; }
            let w = ui.available_width() - 12.0;
            const COLS: [(&str, f32); 6] = [("Empresa ou pessoa", 0.28), ("Telefone", 0.15), ("Etapa", 0.12), ("Origem", 0.16), ("Valor", 0.12), ("Último contato", 0.11)];
            let (hr, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
            let mut x = hr.min.x + 8.0;
            for (n, k) in COLS { line(ui, pos2(x, hr.min.y), w * k, n, reg(12.5), t.mute); x += w * k; }
            right(ui, pos2(hr.max.x - 6.0, hr.min.y), "Prioridade", reg(12.5), t.mute);
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut open = None;
            scroll("leads").show_rows(ui, 48.0, rows.len(), |ui, range| for l in &rows[range] {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 48.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l.name));
                if resp.hovered() || resp.has_focus() { ui.painter().rect_filled(r, 10, t.sunk); }
                ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, t.line));
                let mut x = r.min.x + 8.0;
                line(ui, pos2(x, r.min.y + 6.0), w * COLS[0].1 - 12.0, &l.name, bold(14.0), t.ink);
                line(ui, pos2(x, r.min.y + 26.0), w * COLS[0].1 - 12.0, &[l.contact_name.as_str(), segment_name(&l.segment), &l.city].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(", "), reg(12.5), t.mute);
                let vals = [l.phone.as_deref().map(show_phone).unwrap_or_else(|| "Sem telefone".into()), if l.opt_out { "Não quer mensagens".into() } else { stage_name(&l.stage).into() }, source_name(&l.source).into(),
                    if l.value > 0 { money(l.value) } else { String::new() }, l.last_at.map(day).unwrap_or_else(|| "Nunca".into())];
                for (i, v) in vals.iter().enumerate() { x += w * COLS[i].1; line(ui, pos2(x, r.min.y + 15.0), w * COLS[i + 1].1 - 10.0, v, if i == 3 { bold(13.5) } else { reg(13.5) }, if i == 3 { t.ink } else { t.mute }); }
                right(ui, pos2(r.max.x - 6.0, r.min.y + 15.0), &l.score.to_string(), bold(13.5), if l.score >= 70 { t.gold_ink } else { t.mute });
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() { open = Some(l.id); }
            });
            if let Some(id) = open { self.open(id); }
        });
    }
}
/// Com campanha, os leads entram na lista dela aguardando aprovação, como na busca de empresas.
pub fn import(core: &Shared, campaign: Option<i64>) {
    let me = core.clone();
    core.task("importar", async move {
        let Some(f) = rfd::AsyncFileDialog::new().set_title("Planilha em CSV").add_filter("CSV", &["csv", "txt"]).pick_file().await else { return Ok(()) };
        let bytes = f.read().await;
        // O Excel brasileiro costuma salvar em Windows-1252.
        let text = String::from_utf8(bytes).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect());
        let (n, moved, skip) = import_rows(&me.db(), &parse_csv(&text), campaign)?;
        let mut m = format!("{n} leads importados");
        if moved > 0 { m += &format!(", {moved} que já estavam em Leads entraram na campanha"); }
        if skip > 0 { m += &format!(", {skip} linhas repetidas ou sem nome"); }
        me.toast(m, false);
        Ok(())
    });
}
pub fn import_rows(c: &rusqlite::Connection, rows: &[Vec<(String, String)>], campaign: Option<i64>) -> Res<(usize, usize, usize)> {
    let (mut n, mut moved, mut skip) = (0, 0, 0);
    let tx = c.unchecked_transaction()?;
    let camp: Option<Campaign> = match campaign { Some(id) => Some(one(&tx, "SELECT * FROM campaigns WHERE id=?", [id])?.ok_or_else(|| anyhow::anyhow!("Campanha não encontrada."))?), None => None };
    for r in rows {
        let get = |names: &[&str]| names.iter().find_map(|k| r.iter().find(|x| x.0 == *k && !x.1.is_empty())).map(|x| x.1.clone()).unwrap_or_default();
        let (company, person) = (get(&["empresa", "nome da empresa", "company"]), get(&["contato", "responsavel", "pessoa", "decisor"]));
        let name = [company, get(&["nome", "name", "cliente"]), person.clone()].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
        let mut new = NewLead { phone: normalize_phone(&get(&["telefone", "whatsapp", "celular", "fone", "phone"])), city: get(&["cidade", "city"]), address: get(&["endereco"]), website: get(&["site", "website"]), email: get(&["e-mail", "email"]),
            instagram: get(&["instagram"]), segment: get(&["segmento", "categoria"]), contact_name: person, source: "csv".into(), name, campaign_id: campaign, pending: campaign.is_some(), ..Default::default() };
        if let Some(k) = &camp { if new.city.is_empty() { new.city = k.city.clone(); } if new.segment.is_empty() { new.segment = k.segment.clone(); } }
        if new.name.is_empty() { skip += 1; }
        else if create_lead(&tx, &new)?.is_some() { n += 1; }
        else if adopt(&tx, &new)? { moved += 1; }
        else { skip += 1; }
    }
    tx.commit()?;
    Ok((n, moved, skip))
}
/// Leva para a campanha um lead já cadastrado que não está em outra e com quem ninguém falou ainda.
fn adopt(c: &rusqlite::Connection, new: &NewLead) -> Res<bool> {
    let (Some(camp), Some(phone)) = (new.campaign_id, &new.phone) else { return Ok(false) };
    let id: Option<i64> = val(c, "UPDATE leads SET campaign_id=?1, list_status='pendente' WHERE phone_key=?2 AND campaign_id IS NULL AND stage='novo' AND opt_out=0 AND first_out_at IS NULL AND first_in_at IS NULL
        AND NOT EXISTS (SELECT 1 FROM messages WHERE lead_id=leads.id) RETURNING id", rusqlite::params![camp, phone_key(phone)])?;
    if let Some(id) = id { rescore(c, id)?; }
    Ok(id.is_some())
}
fn export(core: &Shared, leads: &[Lead]) {
    let mut s = String::from("\u{feff}Empresa;Contato;Telefone;E-mail;Site;Cidade;Etapa;Valor;Origem;Precisa de;Próximo passo;Não quer mensagens\r\n");
    for l in leads {
        let (phone, value) = (l.phone.as_deref().map(show_phone).unwrap_or_default(), format!("{},{:02}", l.value / 100, l.value % 100));
        let v: [&str; 12] = [&l.name, &l.contact_name, &phone, &l.email, &l.website, &l.city, stage_name(&l.stage), &value, source_name(&l.source), &l.need, &l.next_step, if l.opt_out { "Sim" } else { "" }];
        let v = v.map(cell);
        s += &v.join(";"); s += "\r\n";
    }
    let me = core.clone();
    core.task("exportar", async move {
        let Some(f) = rfd::AsyncFileDialog::new().set_file_name("leads.csv").add_filter("CSV", &["csv"]).save_file().await else { return Ok(()) };
        f.write(s.as_bytes()).await?;
        me.toast("Planilha salva", false);
        Ok(())
    });
}
/// Protege a célula: aspas, separadores e textos que o Excel executaria como fórmula.
fn cell(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{v}") } else { v.to_string() };
    if v.contains([';', '"', '\n', '\r']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn importa_e_protege() {
        let c = open(std::path::Path::new(":memory:")).unwrap();
        let rows = parse_csv("Empresa,Contato,Telefone\nBar,Zé,83999990001\nBar 2,,83 99999-0001\n,,\n,Ana,83999990002\n");
        assert_eq!(import_rows(&c, &rows, None).unwrap(), (2, 0, 1));
        // Na campanha: um novo, a Ana entra e o Bar, que já conversou, fica de fora.
        c.execute("INSERT INTO campaigns(id,name,segment,city,uf,quantity,created_at) VALUES(7,'Teste','dentista','Recife','PE',10,0)", []).unwrap();
        c.execute("UPDATE leads SET first_in_at=1 WHERE name='Bar'", []).unwrap();
        let rows = parse_csv("Empresa;Telefone\nBar;83999990001\nAna;(83) 99999-0002\nNova;83999990003\n");
        assert_eq!(import_rows(&c, &rows, Some(7)).unwrap(), (1, 1, 1));
        assert_eq!(import_rows(&c, &rows, Some(7)).unwrap(), (0, 0, 3));
        let q = |s: &str| c.query_row(s, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(q("SELECT count(*) FROM leads WHERE campaign_id=7 AND list_status='pendente'"), 2);
        assert_eq!(q("SELECT count(*) FROM leads WHERE name='Nova' AND city='Recife' AND segment='dentista'"), 1);
        assert_eq!(crate::engine::openers_left(&c, 7), 0, "nada é escrito antes da aprovação");
        assert!(import_rows(&c, &rows, Some(99)).is_err());
        assert_eq!(cell("=1+1;\"x\""), "\"'=1+1;\"\"x\"\"\"");
    }
}
