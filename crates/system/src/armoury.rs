//! Abre o Armoury Crate pelo AppUserModelID, achado entre os apps instalados.
//!
//! O ROG Ally usa o "Armoury Crate SE" e os notebooks o "Armoury Crate";
//! os dois são apps da Microsoft Store da ASUS (editor B9ECED6F).

use anyhow::{bail, Result};

/// Nomes conhecidos, em ordem de preferência; usados se a busca não achar nada.
const KNOWN: [&str; 2] = [
    "B9ECED6F.ArmouryCrateSE_qmba6cd70vzyy!App",
    "B9ECED6F.ArmouryCrate_qmba6cd70vzyy!App",
];

/// Monta o AppUserModelID a partir do nome completo do pacote e do Id do app.
/// `B9ECED6F.ArmouryCrateSE_1.5.0.0_x64__qmba6cd70vzyy` + `App`
/// → `B9ECED6F.ArmouryCrateSE_qmba6cd70vzyy!App`.
pub fn aumid(full_name: &str, app_id: &str) -> Option<String> {
    let name = full_name.split('_').next()?;
    let publisher = full_name.rsplit("__").next().filter(|p| *p != full_name)?;
    Some(format!("{name}_{publisher}!{app_id}"))
}

/// Primeiro `<Application Id="...">` do AppxManifest.xml.
pub fn manifest_app_id(xml: &str) -> Option<String> {
    let i = xml.find("<Application ")?;
    let rest = &xml[i..xml[i..].find('>').map(|e| i + e)?];
    let j = rest.find("Id=\"")? + 4;
    let end = rest[j..].find('"')?;
    Some(rest[j..j + end].to_string())
}

/// SE antes do comum: é o do Ally.
fn rank(full_name: &str) -> u8 {
    if full_name.to_ascii_lowercase().contains("armourycratese") {
        0
    } else {
        1
    }
}

/// AppUserModelIDs candidatos: os instalados primeiro, depois os conhecidos.
pub fn candidates() -> Vec<String> {
    let mut found = installed();
    found.sort_by_key(|(full, _)| rank(full));
    let mut out: Vec<String> = found.iter().filter_map(|(f, id)| aumid(f, id)).collect();
    for k in KNOWN {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(k)) {
            out.push(k.to_string());
        }
    }
    out
}

/// Abre o Armoury Crate. Devolve o id do processo, quando o Windows informa.
pub fn open() -> Result<u32> {
    let mut last = String::new();
    for id in candidates() {
        match activate(&id) {
            Ok(pid) => return Ok(pid),
            Err(e) => last = e.to_string(),
        }
    }
    bail!("Armoury Crate não encontrado neste aparelho ({last})")
}

/// Pacotes do usuário cujo nome tem "ArmouryCrate": (nome completo, Id do app).
#[cfg(windows)]
fn installed() -> Vec<(String, String)> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::*;
    const REPO: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let mut out = Vec::new();
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(REPO).as_ptr(),
            0,
            KEY_READ,
            &mut key,
        ) != ERROR_SUCCESS
        {
            return out;
        }
        let mut i = 0;
        loop {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let r = RegEnumKeyExW(
                key,
                i,
                buf.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if r != ERROR_SUCCESS {
                break;
            }
            i += 1;
            let name = String::from_utf16_lossy(&buf[..len as usize]);
            if !name.to_ascii_lowercase().contains("armourycrate") {
                continue;
            }
            // Pasta do pacote, para ler o Id do app no manifesto.
            let sub = wide(&format!(r"{REPO}\{name}"));
            let val = wide("PackageRootFolder");
            let mut path = [0u16; 1024];
            let mut size = (path.len() * 2) as u32;
            let app_id = if RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                path.as_mut_ptr().cast(),
                &mut size,
            ) == ERROR_SUCCESS
            {
                let root = String::from_utf16_lossy(&path[..(size as usize / 2).saturating_sub(1)]);
                std::fs::read_to_string(std::path::Path::new(&root).join("AppxManifest.xml"))
                    .ok()
                    .and_then(|x| manifest_app_id(&x))
            } else {
                None
            };
            out.push((name, app_id.unwrap_or_else(|| "App".into())));
        }
        RegCloseKey(key);
    }
    out
}

#[cfg(not(windows))]
fn installed() -> Vec<(String, String)> {
    Vec::new()
}

#[cfg(windows)]
fn activate(aumid: &str) -> Result<u32> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        ApplicationActivationManager, IApplicationActivationManager, AO_NONE,
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mgr: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
        Ok(mgr.ActivateApplication(&HSTRING::from(aumid), &HSTRING::new(), AO_NONE)?)
    }
}

#[cfg(not(windows))]
fn activate(_: &str) -> Result<u32> {
    bail!("só no Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_aumid() {
        assert_eq!(
            aumid("B9ECED6F.ArmouryCrateSE_1.5.0.0_x64__qmba6cd70vzyy", "App").as_deref(),
            Some("B9ECED6F.ArmouryCrateSE_qmba6cd70vzyy!App")
        );
        assert_eq!(aumid("semseparador", "App"), None);
    }

    #[test]
    fn reads_manifest_id() {
        let xml = r#"<Package><Applications><Application Id="ArmouryCrate" Executable="x.exe"><uap:VisualElements/></Application></Applications></Package>"#;
        assert_eq!(manifest_app_id(xml).as_deref(), Some("ArmouryCrate"));
        assert_eq!(manifest_app_id("<Package/>"), None);
    }

    #[test]
    fn se_comes_first_and_known_are_fallbacks() {
        let c = candidates();
        assert!(c.len() >= 2);
        assert!(c.iter().any(|x| x == KNOWN[0]));
        assert!(rank("B9ECED6F.ArmouryCrateSE_1_x64__q") < rank("B9ECED6F.ArmouryCrate_1_x64__q"));
    }

    #[cfg(windows)]
    #[test]
    fn unknown_app_is_an_error() {
        assert!(activate("Nao.Existe_0000000000000!App").is_err());
    }
}
