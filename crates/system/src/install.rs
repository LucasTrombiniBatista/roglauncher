//! Instalação por usuário, sem administrador.
//!
//! - Copia o programa para `%LOCALAPPDATA%\Programs\RogLauncher`.
//! - Cria o atalho no menu Iniciar.
//! - Abre o launcher ao entrar no Windows (chave Run do usuário).
//! - Aparece em Configurações → Aplicativos instalados, com desinstalar.
//!
//! Desinstalar tira tudo isso e volta o Windows ao que era: nada é trocado
//! além do que o próprio launcher criou.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "RogLauncher";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// Pasta de instalação do usuário.
pub fn install_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs").join(APP_NAME))
}

fn shortcut_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| {
        PathBuf::from(d)
            .join(r"Microsoft\Windows\Start Menu\Programs")
            .join(format!("{APP_NAME}.lnk"))
    })
}

fn quoted(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// O launcher abre sozinho ao entrar no Windows?
pub fn startup_enabled() -> bool {
    reg::get_string(RUN_KEY, APP_NAME).is_some()
}

pub fn set_startup(on: bool, exe: &Path) -> Result<()> {
    if on {
        reg::set_string(RUN_KEY, APP_NAME, &quoted(exe))
    } else {
        reg::delete_value(RUN_KEY, APP_NAME)
    }
}

/// O que a instalação encontrou e fez, para mostrar ao usuário.
#[derive(Debug, Default)]
pub struct Report {
    pub exe: PathBuf,
    pub steps: Vec<String>,
}

/// Instala a partir do programa em execução.
pub fn install(current_exe: &Path, version: &str) -> Result<Report> {
    let dir = install_dir().context("pasta LOCALAPPDATA não encontrada")?;
    std::fs::create_dir_all(&dir).with_context(|| format!("criar {}", dir.display()))?;
    let exe = dir.join("roglauncher.exe");
    let same = same_file(current_exe, &exe);
    if !same {
        std::fs::copy(current_exe, &exe)
            .context("copiar o programa (feche o launcher, se estiver aberto)")?;
    }
    let mut r = Report {
        exe: exe.clone(),
        steps: vec![format!("Programa em {}", dir.display())],
    };

    if let Some(lnk) = shortcut_path() {
        match shortcut::create(&lnk, &exe, &dir) {
            Ok(()) => r.steps.push("Atalho no menu Iniciar".into()),
            Err(e) => r
                .steps
                .push(format!("Atalho no menu Iniciar não criado: {e}")),
        }
    }

    set_startup(true, &exe)?;
    r.steps.push("Abre sozinho ao entrar no Windows".into());

    let key = format!(r"{UNINSTALL_KEY}\{APP_NAME}");
    reg::set_string(&key, "DisplayName", APP_NAME)?;
    reg::set_string(&key, "DisplayVersion", version)?;
    reg::set_string(&key, "Publisher", "Lucas Trombini Batista dos Santos")?;
    reg::set_string(&key, "InstallLocation", &dir.display().to_string())?;
    reg::set_string(&key, "DisplayIcon", &exe.display().to_string())?;
    reg::set_string(
        &key,
        "UninstallString",
        &format!("{} --desinstalar", quoted(&exe)),
    )?;
    reg::set_dword(&key, "NoModify", 1)?;
    reg::set_dword(&key, "NoRepair", 1)?;
    if let Ok(m) = std::fs::metadata(&exe) {
        reg::set_dword(&key, "EstimatedSize", (m.len() / 1024) as u32)?;
    }
    r.steps
        .push("Desinstalar em Configurações → Aplicativos".into());
    Ok(r)
}

/// Tira atalho, início automático e registro. Os dados do usuário ficam.
pub fn uninstall() -> Result<()> {
    reg::delete_value(RUN_KEY, APP_NAME)?;
    reg::delete_tree(&format!(r"{UNINSTALL_KEY}\{APP_NAME}"))?;
    if let Some(lnk) = shortcut_path() {
        let _ = std::fs::remove_file(lnk);
    }
    Ok(())
}

/// Espera o processo `pid` terminar e apaga a pasta de instalação.
/// Roda de uma cópia temporária, porque o Windows não apaga um programa aberto.
pub fn remove_dir_after(pid: u32, dir: &Path) -> Result<()> {
    let expected = install_dir().context("pasta de instalação")?;
    if !same_file(dir, &expected) {
        bail!("pasta inesperada: {}", dir.display());
    }
    wait_pid(pid);
    for _ in 0..20 {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(250)),
        }
    }
    bail!("não deu para apagar {}", dir.display())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

#[cfg(windows)]
fn wait_pid(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 30_000);
            CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
fn wait_pid(_: u32) {}

/// Caixa de mensagem do Windows. Com `ask`, devolve true para "Sim".
pub fn message(title: &str, text: &str, ask: bool) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
        };
        let t = wide(title);
        let m = wide(text);
        let style = if ask {
            MB_YESNO | MB_ICONQUESTION
        } else {
            MB_OK | MB_ICONINFORMATION
        };
        let r = unsafe { MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), style) };
        r == IDYES
    }
    #[cfg(not(windows))]
    {
        let _ = (title, text, ask);
        false
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
mod reg {
    use super::wide;
    use anyhow::{bail, Result};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::*;

    fn open(path: &str, write: bool) -> Option<HKEY> {
        let p = wide(path);
        let mut key: HKEY = std::ptr::null_mut();
        let r = unsafe {
            if write {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    p.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    std::ptr::null(),
                    &mut key,
                    std::ptr::null_mut(),
                )
            } else {
                RegOpenKeyExW(HKEY_CURRENT_USER, p.as_ptr(), 0, KEY_QUERY_VALUE, &mut key)
            }
        };
        (r == ERROR_SUCCESS).then_some(key)
    }

    pub fn get_string(path: &str, name: &str) -> Option<String> {
        let (p, n) = (wide(path), wide(name));
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                p.as_ptr(),
                n.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let len = (size as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    fn set(path: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
        let Some(key) = open(path, true) else {
            bail!("não deu para abrir o registro do usuário")
        };
        let n = wide(name);
        let r =
            unsafe { RegSetValueExW(key, n.as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) };
        unsafe { RegCloseKey(key) };
        if r != ERROR_SUCCESS {
            bail!("não deu para gravar {name} no registro (código {r})");
        }
        Ok(())
    }

    pub fn set_string(path: &str, name: &str, value: &str) -> Result<()> {
        let bytes: Vec<u8> = wide(value).iter().flat_map(|c| c.to_le_bytes()).collect();
        set(path, name, REG_SZ, &bytes)
    }

    pub fn set_dword(path: &str, name: &str, value: u32) -> Result<()> {
        set(path, name, REG_DWORD, &value.to_le_bytes())
    }

    pub fn delete_value(path: &str, name: &str) -> Result<()> {
        let Some(key) = open(path, true) else {
            return Ok(());
        };
        let n = wide(name);
        let r = unsafe { RegDeleteValueW(key, n.as_ptr()) };
        unsafe { RegCloseKey(key) };
        if r != ERROR_SUCCESS && r != ERROR_FILE_NOT_FOUND {
            bail!("não deu para apagar {name} do registro (código {r})");
        }
        Ok(())
    }

    pub fn delete_tree(path: &str) -> Result<()> {
        let p = wide(path);
        let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, p.as_ptr()) };
        if r != ERROR_SUCCESS && r != ERROR_FILE_NOT_FOUND {
            bail!("não deu para apagar a chave de desinstalação (código {r})");
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod reg {
    use anyhow::{bail, Result};
    pub fn get_string(_: &str, _: &str) -> Option<String> {
        None
    }
    pub fn set_string(_: &str, _: &str, _: &str) -> Result<()> {
        bail!("só no Windows")
    }
    pub fn set_dword(_: &str, _: &str, _: u32) -> Result<()> {
        bail!("só no Windows")
    }
    pub fn delete_value(_: &str, _: &str) -> Result<()> {
        Ok(())
    }
    pub fn delete_tree(_: &str) -> Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
mod shortcut {
    use anyhow::Result;
    use std::path::Path;
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    pub fn create(lnk: &Path, target: &Path, workdir: &Path) -> Result<()> {
        unsafe {
            // Já iniciado em outro modo também serve.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(target.as_os_str()))?;
            link.SetWorkingDirectory(&HSTRING::from(workdir.as_os_str()))?;
            link.SetDescription(&HSTRING::from("Launcher de jogos para o ROG Ally"))?;
            if let Some(parent) = lnk.parent() {
                std::fs::create_dir_all(parent)?;
            }
            link.cast::<IPersistFile>()?
                .Save(&HSTRING::from(lnk.as_os_str()), true)?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod shortcut {
    pub fn create(
        _: &std::path::Path,
        _: &std::path::Path,
        _: &std::path::Path,
    ) -> anyhow::Result<()> {
        anyhow::bail!("só no Windows")
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn registry_roundtrip() {
        let key = r"Software\RogLauncherTeste";
        reg::set_string(key, "valor", "C:\\x\\roglauncher.exe").unwrap();
        reg::set_dword(key, "n", 7).unwrap();
        assert_eq!(
            reg::get_string(key, "valor").as_deref(),
            Some("C:\\x\\roglauncher.exe")
        );
        reg::delete_value(key, "valor").unwrap();
        assert_eq!(reg::get_string(key, "valor"), None);
        // Apagar o que não existe não é erro.
        reg::delete_value(key, "valor").unwrap();
        reg::delete_tree(key).unwrap();
        reg::delete_tree(key).unwrap();
    }

    #[test]
    fn shortcut_is_written() {
        let dir = std::env::temp_dir().join(format!("rl-lnk-{}", std::process::id()));
        let lnk = dir.join("teste.lnk");
        let exe = std::env::current_exe().unwrap();
        shortcut::create(&lnk, &exe, &dir).unwrap();
        assert!(lnk.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_to_delete_other_folders() {
        assert!(remove_dir_after(0, &std::env::temp_dir()).is_err());
    }

    #[test]
    fn quoted_paths() {
        assert_eq!(quoted(Path::new(r"C:\a b\r.exe")), "\"C:\\a b\\r.exe\"");
    }
}
