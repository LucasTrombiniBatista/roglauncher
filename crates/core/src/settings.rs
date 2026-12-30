//! Ajustes do usuário (ajustes.toml): botão de voltar e modo da Steam.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub hotkey: Hotkey,
    pub steam: SteamMode,
    pub theme: crate::theme::ThemeSettings,
    /// Procura e instala versões novas sozinho (só na versão instalada).
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            steam: SteamMode::BigPicture,
            theme: Default::default(),
            auto_update: true,
        }
    }
}

/// Combinação segurada durante o jogo. O botão Xbox/Guide não entra:
/// o XInput não informa esse botão, e ele é usado pela Steam e pelo Armoury Crate.
/// Segurar por `return_ms` volta ao launcher com o jogo aberto;
/// continuar segurando até `close_ms` fecha o jogo (0 desliga essa opção).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Hotkey {
    pub buttons: Vec<PadButton>,
    pub return_ms: u32,
    pub close_ms: u32,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            buttons: vec![PadButton::Select, PadButton::Start],
            return_ms: 800,
            close_ms: 3000,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum PadButton {
    Select,
    Start,
    Lb,
    Rb,
    L3,
    R3,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SteamMode {
    /// Abre o Big Picture e o jogo dentro dele.
    BigPicture,
    /// Abre só o jogo, pelo cliente normal.
    Normal,
}

impl Settings {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Ok(toml::from_str(&std::fs::read_to_string(path)?)?)
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// O que o atalho pede ao ser segurado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldAction {
    ReturnToLauncher,
    CloseGame,
}

/// Mede quanto tempo a combinação ficou segurada. Sem relógio próprio: recebe o tempo.
#[derive(Debug, Default)]
pub struct HoldTracker {
    since_ms: Option<u64>,
    fired_return: bool,
    fired_close: bool,
}

impl HoldTracker {
    /// `pressed`: a combinação inteira está apertada agora.
    /// Devolve no máximo uma ação por chamada, cada uma uma vez por aperto.
    pub fn update(&mut self, hk: &Hotkey, pressed: bool, now_ms: u64) -> Option<HoldAction> {
        if !pressed {
            *self = Self::default();
            return None;
        }
        let since = *self.since_ms.get_or_insert(now_ms);
        let held = now_ms.saturating_sub(since);
        if hk.close_ms > 0 && !self.fired_close && held >= hk.close_ms as u64 {
            self.fired_close = true;
            self.fired_return = true;
            return Some(HoldAction::CloseGame);
        }
        if !self.fired_return && held >= hk.return_ms as u64 {
            self.fired_return = true;
            return Some(HoldAction::ReturnToLauncher);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip() {
        let s = Settings::default();
        let txt = toml::to_string_pretty(&s).unwrap();
        assert!(txt.contains("big-picture"));
        assert_eq!(toml::from_str::<Settings>(&txt).unwrap(), s);
        let partial: Settings = toml::from_str("[hotkey]\nreturn_ms = 500\n").unwrap();
        assert_eq!(partial.hotkey.return_ms, 500);
        assert_eq!(partial.hotkey.close_ms, 3000);
    }

    #[test]
    fn hold_fires_return_then_close_once() {
        let hk = Hotkey::default();
        let mut t = HoldTracker::default();
        assert_eq!(t.update(&hk, true, 0), None);
        assert_eq!(t.update(&hk, true, 799), None);
        assert_eq!(t.update(&hk, true, 800), Some(HoldAction::ReturnToLauncher));
        assert_eq!(t.update(&hk, true, 1500), None);
        assert_eq!(t.update(&hk, true, 3000), Some(HoldAction::CloseGame));
        assert_eq!(t.update(&hk, true, 5000), None);
        assert_eq!(t.update(&hk, false, 5001), None);
        assert_eq!(t.update(&hk, true, 6000), None);
    }

    #[test]
    fn short_press_does_nothing_and_close_can_be_disabled() {
        let hk = Hotkey {
            close_ms: 0,
            ..Hotkey::default()
        };
        let mut t = HoldTracker::default();
        t.update(&hk, true, 0);
        assert_eq!(t.update(&hk, false, 300), None);
        t.update(&hk, true, 1000);
        assert_eq!(
            t.update(&hk, true, 1800),
            Some(HoldAction::ReturnToLauncher)
        );
        assert_eq!(t.update(&hk, true, 9000), None);
    }
}
