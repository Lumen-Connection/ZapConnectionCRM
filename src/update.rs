//! Atualização automática pelas versões publicadas no GitHub.
//! Baixa em segundo plano, confere o SHA-256 informado pelo GitHub e deixa o arquivo pronto ao lado do programa.
//! A troca só acontece quando o programa fecha, para nunca interromper um envio.
use crate::{db::*, engine::{Core, Shared}};
use anyhow::{anyhow, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io::Read, path::{Path, PathBuf}, sync::atomic::Ordering, time::Duration};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/Lumen-Connection/ZapConnectionCRM/releases/latest";
const FILES: &str = "https://github.com/Lumen-Connection/ZapConnectionCRM/releases/download/";
const EXE: &str = "Zap Connection.exe";
const EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State { #[default] Idle, Downloading(String), /** Será instalada ao fechar. */ Ready(String), /** Não dá para gravar na pasta do programa. */ Manual(String) }

#[derive(Debug, PartialEq)]
struct Release { version: String, url: String, sha: String }

/// (API, prefixo aceito nos arquivos). Só a versão de desenvolvimento aceita outro servidor, para testes.
fn source() -> (String, String) {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("ZAP_ATUALIZACAO") { return (format!("{u}/latest"), format!("{u}/")); }
    (API.into(), FILES.into())
}
fn enabled() -> bool { !cfg!(debug_assertions) || std::env::var("ZAP_ATUALIZACAO").is_ok() }

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut p = v.split('.').map(|n| n.parse::<u32>().ok());
    let r = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(r)
}
/// Lê a resposta do GitHub. None quando já está na versão mais recente.
fn newer(v: &Value, current: &str, prefix: &str) -> Res<Option<Release>> {
    let bad = || anyhow!("A versão publicada está incompleta. Tente de novo mais tarde.");
    let version = v["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or_else(bad)?;
    if numbers(version).ok_or_else(bad)? <= numbers(current).ok_or_else(bad)? || v["draft"] == true || v["prerelease"] == true { return Ok(None); }
    let name = format!("ZapConnection-v{version}-windows-x64.zip");
    let a = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == name.as_str()).ok_or_else(bad)?;
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(prefix)).ok_or_else(bad)?;
    let sha = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64).ok_or_else(bad)?;
    Ok(Some(Release { version: version.into(), url: url.into(), sha: sha.to_lowercase() }))
}
fn get(url: &str, limit: u64) -> Res<Vec<u8>> {
    let off = || anyhow!("Não foi possível falar com o GitHub. Confira a internet e tente de novo.");
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(900))).timeout_connect(Some(Duration::from_secs(15)))
        .user_agent("zap-connection-crm").https_only(url.starts_with("https://")).http_status_as_error(false).build().into();
    let mut r = a.get(url).call().map_err(|_| off())?;
    match r.status().as_u16() {
        200 => r.body_mut().with_config().limit(limit).read_to_vec().map_err(|_| off()),
        403 | 429 => bail!("O GitHub limitou as consultas desta rede. Tente de novo em uma hora."),
        s => bail!("O GitHub não respondeu como esperado (código {s})."),
    }
}
/// Confere o arquivo baixado e devolve o programa que está dentro dele.
fn unpack(zip: &[u8], sha: &str) -> Res<Vec<u8>> {
    let got: String = Sha256::digest(zip).iter().map(|b| format!("{b:02x}")).collect();
    if got != sha { bail!("O arquivo da atualização chegou alterado ou incompleto e foi descartado."); }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip))?;
    let mut exe = Vec::new();
    z.by_name(EXE)?.take(300 << 20).read_to_end(&mut exe)?;
    if !exe.starts_with(b"MZ") { bail!("A atualização não contém o programa."); }
    Ok(exe)
}
fn beside(exe: &Path, ext: &str) -> PathBuf { let mut p = exe.as_os_str().to_owned(); p.push(ext); p.into() }
fn stage(exe: &Path, new: &[u8]) -> std::io::Result<()> {
    let part = beside(exe, ".parcial");
    std::fs::write(&part, new)?;
    std::fs::rename(part, beside(exe, ".nova"))
}
/// O Windows deixa renomear um programa aberto. Se algo falhar, o anterior volta para o lugar.
fn swap(exe: &Path) -> std::io::Result<()> {
    let (new, old) = (beside(exe, ".nova"), beside(exe, ".antiga"));
    if old.exists() { std::fs::remove_file(&old)?; }
    std::fs::rename(exe, &old)?;
    std::fs::rename(&new, exe).inspect_err(|_| { let _ = std::fs::rename(&old, exe); })
}

/// Apaga sobras da troca anterior. O programa antigo pode levar um instante para fechar.
pub fn clean() {
    if !enabled() { return; }
    let Ok(exe) = std::env::current_exe() else { return };
    for e in [".nova", ".parcial"] { let _ = std::fs::remove_file(beside(&exe, e)); }
    let old = beside(&exe, ".antiga");
    std::thread::spawn(move || for _ in 0..20 {
        if !old.exists() || std::fs::remove_file(&old).is_ok() { break; }
        std::thread::sleep(Duration::from_millis(500));
    });
}
/// Procura agora. `quiet` não avisa quando está tudo em dia nem quando falta internet.
pub fn check(core: &Shared, quiet: bool) {
    let me = core.clone();
    core.task("atualizar", async move { match run(&me).await {
        Ok(true) => Ok(()),
        Ok(false) => { if !quiet { me.toast("Você já tem a versão mais recente", false); } Ok(()) }
        Err(e) => { if matches!(*me.update.lock().unwrap(), State::Downloading(_)) { *me.update.lock().unwrap() = State::Idle; } if quiet { Ok(()) } else { Err(e) } }
    } });
}
async fn run(core: &Shared) -> Res<bool> {
    if matches!(*core.update.lock().unwrap(), State::Ready(_)) { return Ok(true); }
    let (api, prefix) = source();
    let found = tokio::task::spawn_blocking(move || newer(&serde_json::from_slice(&get(&api, 4 << 20)?)?, VERSION, &prefix)).await??;
    let Some(r) = found else { return Ok(false) };
    let set = |s: State| { *core.update.lock().unwrap() = s; core.changed(); };
    let exe = std::env::current_exe()?;
    let probe = beside(&exe, ".parcial");
    if std::fs::write(&probe, b"").and_then(|_| std::fs::remove_file(&probe)).is_err() { set(State::Manual(r.version)); return Ok(true); }
    set(State::Downloading(r.version.clone()));
    tokio::task::spawn_blocking(move || -> Res<()> { Ok(stage(&exe, &unpack(&get(&r.url, 200 << 20)?, &r.sha)?)?) }).await??;
    set(State::Ready(r.version));
    Ok(true)
}
pub fn start(core: &Shared) {
    if !enabled() { return; }
    let me = core.clone();
    core.rt.spawn(async move {
        tokio::time::sleep(Duration::from_secs(if cfg!(debug_assertions) { 1 } else { 8 })).await;
        loop {
            if settings(&me.db()).auto_update { check(&me, true); }
            tokio::time::sleep(EVERY).await;
        }
    });
}
/// Chamado depois que a janela e a conexão fecharam. Diz se deve abrir a versão nova.
pub fn finish(core: &Core) -> Res<bool> {
    if !matches!(*core.update.lock().unwrap(), State::Ready(_)) { return Ok(false); }
    swap(&std::env::current_exe()?).map_err(|e| anyhow!("A atualização não pôde ser instalada, e o programa continua na versão anterior. Abra de novo para tentar outra vez.\n\n{e}"))?;
    Ok(core.reopen.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    fn release(tag: &str, url: &str, digest: Value) -> Value {
        let name = format!("ZapConnection-{tag}-windows-x64.zip");
        json!({"tag_name": tag, "assets": [{"name": "SHA256.txt"}, {"name": name, "browser_download_url": format!("{url}{tag}/{name}"), "digest": digest}]})
    }
    #[test] fn compara_versoes() {
        let ok = json!(format!("sha256:{}", "a".repeat(64)));
        let n = |tag: &str, cur: &str| newer(&release(tag, FILES, ok.clone()), cur, FILES).unwrap().map(|r| r.version);
        assert_eq!(n("v0.1.2", "0.1.1"), Some("0.1.2".into()));
        assert_eq!(n("v0.1.10", "0.1.9"), Some("0.1.10".into()));
        assert_eq!((n("v0.1.1", "0.1.1"), n("v0.1.0", "0.1.1"), n("v0.9.9", "1.0.0")), (None, None, None));
        // Sem conferência, de outro endereço ou com nome estranho: recusa.
        assert!(newer(&release("v9.0.0", FILES, Value::Null), "0.1.1", FILES).is_err());
        assert!(newer(&release("v9.0.0", "https://github.com/outra/pessoa/", ok.clone()), "0.1.1", FILES).is_err());
        assert!(newer(&release("v9.0.0-beta", FILES, ok.clone()), "0.1.1", FILES).is_err());
        let mut pre = release("v9.0.0", FILES, ok); pre["prerelease"] = json!(true);
        assert_eq!(newer(&pre, "0.1.1", FILES).unwrap(), None);
    }
    fn pack(name: &str, body: &[u8]) -> (Vec<u8>, String) {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(body).unwrap();
        let b = z.finish().unwrap().into_inner();
        let h = Sha256::digest(&b).iter().map(|b| format!("{b:02x}")).collect();
        (b, h)
    }
    #[test] fn confere_o_arquivo() {
        let (z, h) = pack(EXE, b"MZ programa");
        assert_eq!(unpack(&z, &h).unwrap(), b"MZ programa");
        assert!(unpack(&z, &"0".repeat(64)).unwrap_err().to_string().contains("descartado"));
        let (z, h) = pack(EXE, b"<html>"); assert!(unpack(&z, &h).is_err());
        let (z, h) = pack("outro.exe", b"MZ"); assert!(unpack(&z, &h).is_err());
    }
    #[test] fn troca_e_desfaz() {
        let d = std::env::temp_dir().join(format!("zap-troca-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join(EXE);
        std::fs::write(&exe, "velho").unwrap();
        assert!(swap(&exe).is_err(), "sem versão nova");
        assert_eq!(std::fs::read(&exe).unwrap(), b"velho", "o anterior volta");
        stage(&exe, b"novo").unwrap(); swap(&exe).unwrap();
        assert_eq!((std::fs::read(&exe).unwrap(), std::fs::read(beside(&exe, ".antiga")).unwrap()), (b"novo".to_vec(), b"velho".to_vec()));
        stage(&exe, b"mais novo").unwrap(); swap(&exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"mais novo");
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Baixa e confere a versão publicada de verdade.
    #[test] #[ignore] fn github_real() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let r = newer(&serde_json::from_slice(&get(API, 4 << 20).unwrap()).unwrap(), "0.0.1", FILES).unwrap().unwrap();
        let exe = unpack(&get(&r.url, 200 << 20).unwrap(), &r.sha).unwrap();
        println!("GITHUB {} com {} MB", r.version, exe.len() >> 20);
    }
}
