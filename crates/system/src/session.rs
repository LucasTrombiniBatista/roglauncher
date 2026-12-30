//! Acompanha o jogo aberto até ele terminar.
//!
//! Emuladores e executáveis: o processo filho.
//! Steam: `HKCU\Software\Valve\Steam\RunningAppID` vale o AppID durante o jogo e 0 depois.

use std::process::Child;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Running,
    Ended {
        seconds: u64,
    },
    /// A Steam nunca informou o jogo: desiste depois de `STEAM_START_TIMEOUT`.
    NeverStarted,
}

/// Tempo para a Steam abrir o jogo (atualizações e Big Picture podem demorar).
pub const STEAM_START_TIMEOUT: Duration = Duration::from_secs(120);

/// Estado da sessão da Steam, sem acesso ao registro: recebe o valor lido.
#[derive(Debug)]
pub struct SteamWatch {
    app_id: u32,
    seen_at: Option<Instant>,
    started: Instant,
}

impl SteamWatch {
    pub fn new(app_id: u32, now: Instant) -> Self {
        Self {
            app_id,
            seen_at: None,
            started: now,
        }
    }

    pub fn observe(&mut self, running: u32, now: Instant) -> Event {
        match self.seen_at {
            None if running == self.app_id => {
                self.seen_at = Some(now);
                Event::Running
            }
            None if now.duration_since(self.started) > STEAM_START_TIMEOUT => Event::NeverStarted,
            None => Event::Running,
            Some(t) if running != self.app_id => Event::Ended {
                seconds: now.duration_since(t).as_secs(),
            },
            Some(_) => Event::Running,
        }
    }
}

pub enum Session {
    Process {
        child: Child,
        started: Instant,
    },
    Steam(SteamWatch),
    /// Link sem como acompanhar (Epic, Xbox): termina na hora.
    Untracked,
}

impl Session {
    pub fn poll(&mut self) -> Event {
        let now = Instant::now();
        match self {
            Session::Process { child, started } => match child.try_wait() {
                Ok(None) => Event::Running,
                _ => Event::Ended {
                    seconds: now.duration_since(*started).as_secs(),
                },
            },
            Session::Steam(w) => w.observe(running_app_id().unwrap_or(0), now),
            Session::Untracked => Event::Ended { seconds: 0 },
        }
    }
}

#[cfg(windows)]
pub fn running_app_id() -> Option<u32> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = "Software\\Valve\\Steam\0".encode_utf16().collect();
    let name: Vec<u16> = "RunningAppID\0".encode_utf16().collect();
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    (rc == 0).then_some(value)
}

#[cfg(not(windows))]
pub fn running_app_id() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_start_then_end() {
        let t0 = Instant::now();
        let mut w = SteamWatch::new(620, t0);
        assert_eq!(w.observe(0, t0 + Duration::from_secs(5)), Event::Running);
        assert_eq!(w.observe(620, t0 + Duration::from_secs(10)), Event::Running);
        assert_eq!(
            w.observe(620, t0 + Duration::from_secs(500)),
            Event::Running
        );
        assert_eq!(
            w.observe(0, t0 + Duration::from_secs(70)),
            Event::Ended { seconds: 60 }
        );
    }

    #[test]
    fn steam_never_started() {
        let t0 = Instant::now();
        let mut w = SteamWatch::new(620, t0);
        assert_eq!(
            w.observe(0, t0 + Duration::from_secs(121)),
            Event::NeverStarted
        );
    }

    #[test]
    fn another_game_running_is_not_ours() {
        let t0 = Instant::now();
        let mut w = SteamWatch::new(620, t0);
        assert_eq!(w.observe(400, t0 + Duration::from_secs(1)), Event::Running);
        assert_eq!(w.observe(620, t0 + Duration::from_secs(2)), Event::Running);
        assert_eq!(
            w.observe(400, t0 + Duration::from_secs(3)),
            Event::Ended { seconds: 1 }
        );
    }

    #[test]
    fn process_session_ends() {
        let child = std::process::Command::new("cmd")
            .args(["/C", "exit"])
            .spawn()
            .unwrap();
        let mut s = Session::Process {
            child,
            started: Instant::now(),
        };
        let mut ended = false;
        for _ in 0..100 {
            if let Event::Ended { .. } = s.poll() {
                ended = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(ended);
    }
}
