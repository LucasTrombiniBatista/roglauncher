//! ROMs locais, a partir de emuladores.toml.

use std::path::Path;

use rl_core::{EmulatorConfig, Game, Launch, Origin};
use walkdir::WalkDir;

pub fn scan(cfg: &EmulatorConfig) -> Vec<Game> {
    let mut games = Vec::new();
    for (id, sys) in &cfg.systems {
        if !sys.roms.is_dir() {
            continue;
        }
        for e in WalkDir::new(&sys.roms).max_depth(3).into_iter().flatten() {
            let p = e.path();
            if e.file_type().is_file() && sys.accepts(p) {
                games.push(Game::new(
                    Origin::Rom,
                    id.clone(),
                    title_from(p),
                    Launch::Rom {
                        path: p.to_path_buf(),
                    },
                ));
            }
        }
    }
    games
}

/// "Chrono Trigger (USA) [!].sfc" -> "Chrono Trigger"
pub fn title_from(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cut = stem.find(['(', '[']).unwrap_or(stem.len());
    let t = stem[..cut].replace('_', " ");
    let t = t.trim();
    if t.is_empty() {
        stem
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_core::SystemConfig;

    #[test]
    fn cleans_titles() {
        assert_eq!(
            title_from(Path::new("Chrono Trigger (USA) [!].sfc")),
            "Chrono Trigger"
        );
        assert_eq!(title_from(Path::new("(prototype).sfc")), "(prototype)");
    }

    #[test]
    fn scans_by_extension() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Zelda (USA).sfc"), b"").unwrap();
        std::fs::write(dir.path().join("readme.txt"), b"").unwrap();
        let mut cfg = EmulatorConfig::default();
        cfg.systems.insert(
            "snes".into(),
            SystemConfig {
                name: "Super Nintendo".into(),
                executable: "retroarch.exe".into(),
                args: vec!["{rom}".into()],
                roms: dir.path().into(),
                extensions: vec!["sfc".into()],
            },
        );
        let g = scan(&cfg);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].title, "Zelda");
        assert_eq!(g[0].system, "snes");
    }
}
