//! Atualização automática pelas releases do GitHub.
//!
//! 1. Lê a última release em `api.github.com` (só sai o pedido, sem dados do usuário).
//! 2. Se a versão for mais nova, baixa `roglauncher.exe` e `roglauncher.exe.sha256`.
//! 3. Confere o SHA-256 e troca o programa instalado: o Windows deixa renomear
//!    um programa aberto, então o atual vira `.old` e o novo toma o lugar.
//! 4. O launcher reinicia quando não há jogo aberto; o `.old` é apagado na volta.

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const REPO: &str = "LucasTrombiniBatista/roglauncher";
const EXE: &str = "roglauncher.exe";
const MAX_EXE: u64 = 200 * 1024 * 1024;

/// Hosts aceitos, inclusive nos redirecionamentos do download.
const HOSTS: [&str; 4] = [
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub exe_url: String,
    pub sha_url: String,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

/// "v0.0.12" ou "0.0.12" → (0, 0, 12).
pub fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u32>().ok());
    let r = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(r)
}

pub fn is_newer(current: &str, tag: &str) -> bool {
    match (parse_version(current), parse_version(tag)) {
        (Some(c), Some(t)) => t > c,
        _ => false,
    }
}

/// Lê a resposta de `/releases/latest`; exige o executável e o arquivo de hash.
pub fn parse_release(json: &str) -> Result<Release> {
    let r: ApiRelease = serde_json::from_str(json).context("resposta do GitHub inválida")?;
    ensure!(!r.draft, "release em rascunho");
    let url = |name: &str| {
        r.assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
            .map(|a| a.browser_download_url.clone())
    };
    let exe_url = url(EXE).context("release sem roglauncher.exe")?;
    let sha_url = url(&format!("{EXE}.sha256")).context("release sem roglauncher.exe.sha256")?;
    ensure!(
        is_trusted(&exe_url) && is_trusted(&sha_url),
        "endereço de download não aceito"
    );
    Ok(Release {
        tag: r.tag_name,
        exe_url,
        sha_url,
    })
}

pub fn is_trusted(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    HOSTS.contains(&host.to_ascii_lowercase().as_str())
}

/// Primeiro campo de um arquivo no formato do `sha256sum`.
pub fn parse_sha(text: &str) -> Option<String> {
    let h = text
        .split_whitespace()
        .next()?
        .trim_start_matches('\\')
        .to_ascii_lowercase();
    (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then_some(h)
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub struct Updater {
    agent: ureq::Agent,
}

impl Default for Updater {
    fn default() -> Self {
        Self::new()
    }
}

impl Updater {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(120))
            .redirects(0)
            .user_agent("roglauncher")
            .build();
        Self { agent }
    }

    /// GET seguindo até 5 redirecionamentos, todos para hosts aceitos.
    fn get(&self, url: &str) -> Result<ureq::Response> {
        let mut url = url.to_string();
        for _ in 0..6 {
            ensure!(is_trusted(&url), "endereço não aceito: {url}");
            let r = self
                .agent
                .get(&url)
                .set("Accept", "application/vnd.github+json, */*")
                .call();
            let r = match r {
                Ok(r) => r,
                Err(ureq::Error::Status(_, r)) => r,
                Err(e) => return Err(e.into()),
            };
            match r.status() {
                200 => return Ok(r),
                301 | 302 | 303 | 307 | 308 => {
                    url = r
                        .header("Location")
                        .context("redirecionamento sem destino")?
                        .to_string();
                }
                404 => bail!("nenhuma versão publicada"),
                s => bail!("GitHub respondeu {s}"),
            }
        }
        bail!("redirecionamentos demais")
    }

    /// Última release, se for mais nova que `current`.
    pub fn check(&self, current: &str) -> Result<Option<Release>> {
        let json = self
            .get(&format!(
                "https://api.github.com/repos/{REPO}/releases/latest"
            ))?
            .into_string()?;
        let rel = parse_release(&json)?;
        Ok(is_newer(current, &rel.tag).then_some(rel))
    }

    /// Baixa e confere; devolve o caminho do executável novo, ao lado do atual.
    pub fn download(&self, rel: &Release, dir: &Path) -> Result<PathBuf> {
        let sha_text = self.get(&rel.sha_url)?.into_string()?;
        let expected = parse_sha(&sha_text).context("arquivo de hash inválido")?;
        let mut data = Vec::new();
        self.get(&rel.exe_url)?
            .into_reader()
            .take(MAX_EXE)
            .read_to_end(&mut data)?;
        verify(&data, &expected)?;
        let path = dir.join("roglauncher.new.exe");
        std::fs::write(&path, &data).with_context(|| format!("gravar {}", path.display()))?;
        Ok(path)
    }
}

pub fn verify(data: &[u8], expected: &str) -> Result<()> {
    // Executável do Windows começa com "MZ".
    ensure!(
        data.starts_with(b"MZ"),
        "o arquivo baixado não é um programa"
    );
    let got = sha256_hex(data);
    ensure!(
        got == expected,
        "o arquivo baixado não confere (SHA-256 diferente)"
    );
    Ok(())
}

/// Troca `exe` por `new_exe`; o atual fica como `.old` até a próxima abertura.
pub fn apply(exe: &Path, new_exe: &Path) -> Result<()> {
    let old = exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).context("renomear o programa atual")?;
    if let Err(e) = std::fs::rename(new_exe, exe) {
        // Desfaz para não deixar o launcher sem programa.
        let _ = std::fs::rename(&old, exe);
        return Err(anyhow::anyhow!(e).context("colocar a versão nova"));
    }
    Ok(())
}

/// Apaga sobras de uma atualização anterior.
pub fn cleanup(exe: &Path) {
    let _ = std::fs::remove_file(exe.with_extension("old.exe"));
    if let Some(dir) = exe.parent() {
        let _ = std::fs::remove_file(dir.join("roglauncher.new.exe"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.0.12"), Some((0, 0, 12)));
        assert_eq!(parse_version("1.2.3-beta"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2"), None);
        assert!(is_newer("0.0.2", "v0.0.3"));
        assert!(is_newer("0.0.9", "v0.0.10"));
        assert!(!is_newer("0.0.2", "v0.0.2"));
        assert!(!is_newer("0.1.0", "v0.0.9"));
        assert!(!is_newer("0.0.2", "lixo"));
    }

    #[test]
    fn release_json() {
        let json = r#"{"tag_name":"v0.0.3","draft":false,"assets":[
            {"name":"roglauncher.exe","browser_download_url":"https://github.com/LucasTrombiniBatista/roglauncher/releases/download/v0.0.3/roglauncher.exe"},
            {"name":"roglauncher.exe.sha256","browser_download_url":"https://github.com/LucasTrombiniBatista/roglauncher/releases/download/v0.0.3/roglauncher.exe.sha256"}]}"#;
        let r = parse_release(json).unwrap();
        assert_eq!(r.tag, "v0.0.3");
        assert!(r.exe_url.ends_with("/roglauncher.exe"));

        let no_hash = r#"{"tag_name":"v0.0.3","assets":[{"name":"roglauncher.exe","browser_download_url":"https://github.com/x"}]}"#;
        assert!(parse_release(no_hash).is_err());
        let evil = r#"{"tag_name":"v9","assets":[
            {"name":"roglauncher.exe","browser_download_url":"https://evil.example/r.exe"},
            {"name":"roglauncher.exe.sha256","browser_download_url":"https://github.com/x"}]}"#;
        assert!(parse_release(evil).is_err());
    }

    #[test]
    fn trusted_hosts() {
        assert!(is_trusted("https://objects.githubusercontent.com/a?b"));
        assert!(!is_trusted("http://github.com/x"));
        assert!(!is_trusted("https://github.com.evil.example/x"));
        assert!(!is_trusted("https://evilgithub.com/x"));
    }

    #[test]
    fn hash_checks() {
        let data = b"MZ resto do programa";
        let h = sha256_hex(data);
        assert_eq!(
            parse_sha(&format!("{h} *roglauncher.exe\n")),
            Some(h.clone())
        );
        assert_eq!(parse_sha(&format!("\\{h} *C:\\\\x.exe")), Some(h.clone()));
        assert_eq!(parse_sha("curto"), None);
        assert!(verify(data, &h).is_ok());
        assert!(verify(b"MZ outro", &h).is_err());
        assert!(verify(b"nao e exe", &sha256_hex(b"nao e exe")).is_err());
    }

    #[test]
    fn swap_and_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("roglauncher.exe");
        let new = dir.path().join("roglauncher.new.exe");
        std::fs::write(&exe, "velho").unwrap();
        std::fs::write(&new, "novo").unwrap();
        apply(&exe, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "novo");
        assert!(dir.path().join("roglauncher.old.exe").exists());
        cleanup(&exe);
        assert!(!dir.path().join("roglauncher.old.exe").exists());
        // Sem a versão nova, o programa atual continua no lugar.
        assert!(apply(&exe, &new).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "novo");
    }
}
