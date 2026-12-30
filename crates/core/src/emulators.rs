use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Conteúdo de `emuladores.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmulatorConfig {
    #[serde(default)]
    pub systems: BTreeMap<String, SystemConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SystemConfig {
    /// Nome mostrado na tela, ex.: "PlayStation 2".
    pub name: String,
    pub executable: PathBuf,
    /// Argumentos; `{rom}` é trocado pelo caminho da ROM.
    #[serde(default)]
    pub args: Vec<String>,
    pub roms: PathBuf,
    pub extensions: Vec<String>,
}

impl EmulatorConfig {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        Ok(toml::from_str(text)?)
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::parse(&std::fs::read_to_string(path)?)
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

impl SystemConfig {
    /// Argumentos finais, cada um separado: nunca passam por um shell.
    pub fn args_for(&self, rom: &Path) -> Vec<String> {
        let rom = rom.to_string_lossy();
        self.args.iter().map(|a| a.replace("{rom}", &rom)).collect()
    }

    pub fn accepts(&self, path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                self.extensions
                    .iter()
                    .any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(e))
            })
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[systems.ps2]
name = "PlayStation 2"
executable = 'C:\Emulation\tools\pcsx2\pcsx2.exe'
args = ["-fullscreen", "{rom}"]
roms = 'D:\Emulation\roms\ps2'
extensions = ["chd", ".iso"]
"#;

    #[test]
    fn parses_and_builds_args() {
        let cfg = EmulatorConfig::parse(SAMPLE).unwrap();
        let ps2 = &cfg.systems["ps2"];
        assert_eq!(ps2.name, "PlayStation 2");
        let args = ps2.args_for(Path::new(r"D:\roms\Sotc (USA).chd"));
        assert_eq!(
            args,
            vec![
                "-fullscreen".to_string(),
                r"D:\roms\Sotc (USA).chd".to_string()
            ]
        );
    }

    #[test]
    fn extension_match_ignores_dot_and_case() {
        let cfg = EmulatorConfig::parse(SAMPLE).unwrap();
        let ps2 = &cfg.systems["ps2"];
        assert!(ps2.accepts(Path::new("a.CHD")));
        assert!(ps2.accepts(Path::new("a.iso")));
        assert!(!ps2.accepts(Path::new("a.txt")));
    }

    #[test]
    fn roundtrip() {
        let cfg = EmulatorConfig::parse(SAMPLE).unwrap();
        let again = EmulatorConfig::parse(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        assert_eq!(cfg, again);
    }
}
