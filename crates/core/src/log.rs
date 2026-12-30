//! Log local em texto, para diagnosticar problemas no Ally.
//! Nunca grava a chave da API e troca a pasta do usuário por %USERPROFILE%.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Tamanho máximo antes de girar para `.1`.
const MAX_BYTES: u64 = 512 * 1024;

static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("roglauncher.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > MAX_BYTES)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(&path, dir.join("roglauncher.log.1"));
    }
    *FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
}

pub fn info(msg: impl AsRef<str>) {
    write("INFO", msg.as_ref());
}

pub fn error(msg: impl AsRef<str>) {
    write("ERRO", msg.as_ref());
}

fn write(level: &str, msg: &str) {
    let guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = guard.as_ref() else { return };
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let line = format!("{} {level} {}\n", timestamp(), redact(msg, &home));
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Segundos desde 1970, em UTC; legível o bastante para ordenar.
fn timestamp() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = (s / 86_400, s % 86_400);
    let (y, m, d) = civil(days as i64);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Dias desde 1970 para data (algoritmo de Howard Hinnant).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Tira a pasta do usuário e qualquer sequência que pareça chave de API (32+ letras e números).
pub fn redact(msg: &str, home: &str) -> String {
    let mut out = if home.len() > 3 {
        replace_ci(msg, home, "%USERPROFILE%")
    } else {
        msg.to_string()
    };
    let mut result = String::with_capacity(out.len());
    let mut run = String::new();
    for c in out.drain(..) {
        if c.is_ascii_alphanumeric() {
            run.push(c);
        } else {
            flush(&mut run, &mut result);
            result.push(c);
        }
    }
    flush(&mut run, &mut result);
    result
}

fn flush(run: &mut String, out: &mut String) {
    let looks_like_key = run.len() >= 32
        && run.chars().any(|c| c.is_ascii_digit())
        && run.chars().any(|c| c.is_ascii_alphabetic());
    out.push_str(if looks_like_key { "[oculto]" } else { run });
    run.clear();
}

fn replace_ci(text: &str, needle: &str, with: &str) -> String {
    let lower = text.to_lowercase();
    let n = needle.to_lowercase();
    // Só troca quando minúsculas não mudam o tamanho (caso normal de caminhos).
    if lower.len() != text.len() {
        return text.replace(needle, with);
    }
    let mut out = String::new();
    let mut i = 0;
    while let Some(pos) = lower[i..].find(&n) {
        out.push_str(&text[i..i + pos]);
        out.push_str(with);
        i += pos + n.len();
    }
    out.push_str(&text[i..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_home_and_keys() {
        let msg =
            r"Falha em c:\users\lucas\AppData\x.db com chave 0123456789abcdef0123456789abcdef";
        let r = redact(msg, r"C:\Users\lucas");
        assert_eq!(r, r"Falha em %USERPROFILE%\AppData\x.db com chave [oculto]");
        assert_eq!(redact("AppID 367520", ""), "AppID 367520");
    }

    #[test]
    fn dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_817), (2026, 12, 30));
    }

    #[test]
    fn writes_and_rotates() {
        let dir = tempfile_dir();
        let big = dir.join("roglauncher.log");
        std::fs::write(&big, vec![b'x'; (MAX_BYTES + 1) as usize]).unwrap();
        init(&dir);
        info("abriu");
        assert!(dir.join("roglauncher.log.1").exists());
        let text = std::fs::read_to_string(&big).unwrap();
        assert!(text.contains("INFO abriu"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tempfile_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("rl-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
