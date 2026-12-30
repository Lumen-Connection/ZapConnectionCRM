#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![recursion_limit = "512"]
#![allow(clippy::field_reassign_with_default, clippy::too_many_arguments, clippy::type_complexity)]
//! Zap Connection: CRM de prospecção e captação da Lumen Connection, com WhatsApp.
mod ai; mod crm; mod db; mod demo; mod engine; mod rules; mod search; mod ui; mod wa;
use std::path::PathBuf;

fn main() {
    if let Err(e) = run() {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Zap Connection").set_description(format!("O programa não pôde abrir.\n\n{e}")).show();
        std::process::exit(1);
    }
}
fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().any(|a| a == "--demo");
    let dir = match args.iter().position(|a| a == "--dados").and_then(|i| args.get(i + 1)) {
        Some(d) => PathBuf::from(d),
        None if demo => std::env::temp_dir().join("zap-connection-demo"),
        None => PathBuf::from(std::env::var("APPDATA").map_err(|_| anyhow::anyhow!("A pasta de dados do Windows não foi encontrada."))?).join("Zap Connection"),
    };
    std::fs::create_dir_all(&dir)?;
    // Duas cópias abertas enviariam a mesma fila: a segunda não abre.
    let lock = std::fs::File::create(dir.join("em-uso"))?;
    if !demo && lock.try_lock().is_err() { anyhow::bail!("O Zap Connection já está aberto."); }
    #[allow(deprecated)] // aviso sobre pós-quântico; o ring evita compilar outra biblioteca de criptografia
    let _ = rustls::crypto::ring::default_provider().install_default();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let c = if demo { let c = db::open(std::path::Path::new(":memory:"))?; demo::fill(&c)?; c } else { db::open(&dir.join("crm.db"))? };
    let core = engine::Core::new(c, dir, demo, rt.handle().clone());
    if !demo { engine::load_keys(&core); }
    // Antes de saber o nome da empresa nada conecta nem envia: a tela de primeiro uso liga o resto.
    let ready = db::settings(&core.db()).ready;
    if ready { engine::start(&core); if wa::has_session(&core) { wa::connect(&core); } }

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icone.png"))?;
    let viewport = eframe::egui::ViewportBuilder::default().with_inner_size([1320.0, 820.0]).with_min_inner_size([960.0, 600.0]).with_icon(icon).with_title("Zap Connection");
    let me = core.clone();
    let r = eframe::run_native("zap-connection", eframe::NativeOptions { viewport, centered: true, ..Default::default() }, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, me)))));
    wa::shutdown(&core);
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    r.map_err(|e| anyhow::anyhow!("A janela não pôde ser criada: {e}"))
}
