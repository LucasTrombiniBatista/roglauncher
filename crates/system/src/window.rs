//! Janelas: trazer o launcher para frente e fechar o jogo em primeiro plano.
//! Só mexe em processos do próprio usuário; nada pede administrador.

/// Processos que nunca são fechados pelo atalho.
const PROTECTED: &[&str] = &[
    "explorer.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "armourycrate.exe",
    "armourycrateuwp.exe",
    "applicationframehost.exe",
    "roglauncher.exe",
];

pub fn is_protected(exe_name: &str) -> bool {
    PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(exe_name))
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, HWND, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
        WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_MENU};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, PostMessageW,
        SetForegroundWindow, ShowWindow, SW_RESTORE, WM_CLOSE,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// Traz a janela com esse título para frente.
    pub fn bring_to_front(title: &str) -> bool {
        let t = wide(title);
        unsafe {
            let hwnd: HWND = FindWindowW(std::ptr::null(), t.as_ptr());
            if hwnd.is_null() {
                return false;
            }
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            // O Windows só libera trocar o foco para quem recebeu entrada:
            // um toque de Alt simulado cumpre essa regra.
            keybd_event(VK_MENU as u8, 0, 0, 0);
            keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
            SetForegroundWindow(hwnd) != 0
        }
    }

    /// A janela em primeiro plano é do próprio launcher?
    pub fn launcher_is_foreground() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            pid == GetCurrentProcessId()
        }
    }

    /// Nome do executável da janela em primeiro plano, com o PID.
    pub fn foreground_process() -> Option<(u32, String, HWND)> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == GetCurrentProcessId() {
                return None;
            }
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            if ok == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            let name = path.rsplit('\\').next().unwrap_or(&path).to_string();
            Some((pid, name, hwnd))
        }
    }

    /// Pede para o jogo em primeiro plano fechar; se não fechar em 5 s, encerra o processo.
    pub fn close_foreground_game() -> anyhow::Result<String> {
        let Some((pid, name, hwnd)) = foreground_process() else {
            anyhow::bail!("Nenhum jogo em primeiro plano");
        };
        if super::is_protected(&name) {
            anyhow::bail!("{name} não é fechado pelo atalho");
        }
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            let h = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                return Ok(name);
            }
            if WaitForSingleObject(h, Duration::from_secs(5).as_millis() as u32) != WAIT_OBJECT_0 {
                TerminateProcess(h, 1);
            }
            CloseHandle(h);
        }
        Ok(name)
    }
}

#[cfg(windows)]
pub use imp::{bring_to_front, close_foreground_game, launcher_is_foreground};

/// Executável da janela em primeiro plano, se não for o launcher.
#[cfg(windows)]
pub fn foreground_exe() -> Option<String> {
    imp::foreground_process().map(|(_, name, _)| name)
}

#[cfg(not(windows))]
pub fn foreground_exe() -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn bring_to_front(_title: &str) -> bool {
    false
}

#[cfg(not(windows))]
pub fn launcher_is_foreground() -> bool {
    true
}

#[cfg(not(windows))]
pub fn close_foreground_game() -> anyhow::Result<String> {
    anyhow::bail!("Só no Windows")
}

#[cfg(test)]
mod tests {
    #[test]
    fn protects_system_apps() {
        assert!(super::is_protected("Steam.exe"));
        assert!(super::is_protected("explorer.EXE"));
        assert!(!super::is_protected("pcsx2-qt.exe"));
    }
}
