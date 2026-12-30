//! Chave do SteamGridDB no Gerenciador de Credenciais do Windows.
//! Fica fora do repositório e dos arquivos de configuração.

pub const TARGET: &str = "RogLauncher/SteamGridDB";

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn read(target: &str) -> Option<String> {
        let t = wide(target);
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            if CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) == 0 {
                return None;
            }
            let c = &*cred;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            let value = String::from_utf8(bytes.to_vec()).ok();
            CredFree(cred.cast());
            value
        }
    }

    pub fn write(target: &str, value: &str) -> anyhow::Result<()> {
        let mut t = wide(target);
        let mut user = wide("roglauncher");
        let mut blob = value.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: t.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: unsafe { std::mem::zeroed() },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        if unsafe { CredWriteW(&cred, 0) } == 0 {
            anyhow::bail!("Não deu para gravar no Gerenciador de Credenciais");
        }
        Ok(())
    }

    pub fn delete(target: &str) {
        let t = wide(target);
        unsafe {
            CredDeleteW(t.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(windows)]
pub use imp::{delete, read, write};

#[cfg(not(windows))]
pub fn read(_target: &str) -> Option<String> {
    None
}
#[cfg(not(windows))]
pub fn write(_target: &str, _value: &str) -> anyhow::Result<()> {
    anyhow::bail!("Só no Windows")
}
#[cfg(not(windows))]
pub fn delete(_target: &str) {}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn roundtrip() {
        let t = format!("RogLauncher/Teste-{}", std::process::id());
        super::write(&t, "chave-de-teste").unwrap();
        assert_eq!(super::read(&t).as_deref(), Some("chave-de-teste"));
        super::delete(&t);
        assert_eq!(super::read(&t), None);
    }
}
