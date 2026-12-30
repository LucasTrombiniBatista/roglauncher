//! Gera emuladores.toml a partir das pastas do EmuDeck no Windows.
//!
//! ROMs: `<unidade>:\Emulation\roms\<sistema>`.
//! Emuladores: `%APPDATA%\emudeck\Emulators\<emulador>`.

use std::path::{Path, PathBuf};

use rl_core::{EmulatorConfig, SystemConfig};

/// Como cada sistema abre. `exe_prefix` aceita variações de nome do executável.
struct Known {
    system: &'static str,
    name: &'static str,
    emu_dir: &'static str,
    exe_prefix: &'static str,
    args: &'static [&'static str],
    extensions: &'static [&'static str],
}

const RA: &str = "RetroArch";

const KNOWN: &[Known] = &[
    Known {
        system: "ps2",
        name: "PlayStation 2",
        emu_dir: "PCSX2-Qt",
        exe_prefix: "pcsx2-qt",
        args: &["-batch", "-fullscreen", "--", "{rom}"],
        extensions: &["chd", "iso", "cso"],
    },
    Known {
        system: "psx",
        name: "PlayStation",
        emu_dir: "duckstation",
        exe_prefix: "duckstation-qt",
        args: &["-batch", "-fullscreen", "{rom}"],
        extensions: &["chd", "cue", "pbp", "m3u"],
    },
    Known {
        system: "psp",
        name: "PSP",
        emu_dir: "PPSSPP",
        exe_prefix: "PPSSPPWindows64",
        args: &["--fullscreen", "{rom}"],
        extensions: &["iso", "cso", "chd"],
    },
    Known {
        system: "gc",
        name: "GameCube",
        emu_dir: "Dolphin-x64",
        exe_prefix: "Dolphin",
        args: &["-b", "-e", "{rom}"],
        extensions: &["rvz", "iso", "gcz"],
    },
    Known {
        system: "wii",
        name: "Wii",
        emu_dir: "Dolphin-x64",
        exe_prefix: "Dolphin",
        args: &["-b", "-e", "{rom}"],
        extensions: &["rvz", "iso", "wbfs"],
    },
    Known {
        system: "snes",
        name: "Super Nintendo",
        emu_dir: RA,
        exe_prefix: "retroarch",
        args: &["-f", "-L", r"cores\snes9x_libretro.dll", "{rom}"],
        extensions: &["sfc", "smc", "zip"],
    },
    Known {
        system: "nes",
        name: "NES",
        emu_dir: RA,
        exe_prefix: "retroarch",
        args: &["-f", "-L", r"cores\mesen_libretro.dll", "{rom}"],
        extensions: &["nes", "zip"],
    },
    Known {
        system: "gba",
        name: "Game Boy Advance",
        emu_dir: RA,
        exe_prefix: "retroarch",
        args: &["-f", "-L", r"cores\mgba_libretro.dll", "{rom}"],
        extensions: &["gba", "zip"],
    },
    Known {
        system: "gb",
        name: "Game Boy",
        emu_dir: RA,
        exe_prefix: "retroarch",
        args: &["-f", "-L", r"cores\gambatte_libretro.dll", "{rom}"],
        extensions: &["gb", "zip"],
    },
    Known {
        system: "gbc",
        name: "Game Boy Color",
        emu_dir: RA,
        exe_prefix: "retroarch",
        args: &["-f", "-L", r"cores\gambatte_libretro.dll", "{rom}"],
        extensions: &["gbc", "zip"],
    },
    Known {
        system: "n64",
        name: "Nintendo 64",
        emu_dir: RA,
        exe_prefix: "retroarch",
        args: &["-f", "-L", r"cores\mupen64plus_next_libretro.dll", "{rom}"],
        extensions: &["z64", "n64", "v64", "zip"],
    },
    Known {
        system: "genesis",
        name: "Mega Drive",
        emu_dir: RA,
        exe_prefix: "retroarch",
        args: &["-f", "-L", r"cores\genesis_plus_gx_libretro.dll", "{rom}"],
        extensions: &["md", "gen", "bin", "zip"],
    },
    Known {
        system: "nds",
        name: "Nintendo DS",
        emu_dir: "melonDS",
        exe_prefix: "melonDS",
        args: &["-f", "{rom}"],
        extensions: &["nds", "zip"],
    },
];

/// Procura `Emulation\roms` nas unidades C a Z.
pub fn find_emulation_root() -> Option<PathBuf> {
    ('C'..='Z')
        .map(|d| PathBuf::from(format!(r"{d}:\Emulation")))
        .find(|p| p.join("roms").is_dir())
}

pub fn default_emulators_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("emudeck").join("Emulators"))
}

/// Monta a configuração só com sistemas que têm pasta de ROMs e emulador instalado.
/// Devolve também os sistemas com ROMs mas sem emulador, para avisar na tela.
pub fn detect(emulation_root: &Path, emulators_dir: &Path) -> (EmulatorConfig, Vec<String>) {
    let mut cfg = EmulatorConfig::default();
    let mut missing = Vec::new();
    for k in KNOWN {
        let roms = emulation_root.join("roms").join(k.system);
        if !roms.is_dir() {
            continue;
        }
        match find_exe(&emulators_dir.join(k.emu_dir), k.exe_prefix) {
            Some(executable) => {
                cfg.systems.insert(
                    k.system.to_string(),
                    SystemConfig {
                        name: k.name.to_string(),
                        executable,
                        args: k.args.iter().map(|s| s.to_string()).collect(),
                        roms,
                        extensions: k.extensions.iter().map(|s| s.to_string()).collect(),
                    },
                );
            }
            None => missing.push(k.name.to_string()),
        }
    }
    (cfg, missing)
}

/// Primeiro .exe da pasta cujo nome começa com o prefixo (sem diferenciar maiúsculas).
fn find_exe(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let prefix = prefix.to_lowercase();
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            name.starts_with(&prefix) && name.ends_with(".exe")
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_installed_and_reports_missing() {
        let root = tempfile::tempdir().unwrap();
        let emus = tempfile::tempdir().unwrap();
        for s in ["ps2", "snes", "gc"] {
            std::fs::create_dir_all(root.path().join("roms").join(s)).unwrap();
        }
        std::fs::create_dir_all(emus.path().join("PCSX2-Qt")).unwrap();
        std::fs::write(
            emus.path().join("PCSX2-Qt").join("pcsx2-qtx64-avx2.exe"),
            b"",
        )
        .unwrap();
        std::fs::create_dir_all(emus.path().join("RetroArch")).unwrap();
        std::fs::write(emus.path().join("RetroArch").join("retroarch.exe"), b"").unwrap();

        let (cfg, missing) = detect(root.path(), emus.path());
        assert_eq!(cfg.systems.keys().collect::<Vec<_>>(), vec!["ps2", "snes"]);
        assert!(cfg.systems["ps2"]
            .executable
            .ends_with("pcsx2-qtx64-avx2.exe"));
        assert_eq!(missing, vec!["GameCube"]);
    }
}
