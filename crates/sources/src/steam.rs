//! Jogos instalados da Steam via libraryfolders.vdf e appmanifest_*.acf.

use std::path::{Path, PathBuf};

use rl_core::{Game, Launch, Origin};

use crate::vdf;

/// AppIDs que não são jogos (Steamworks, Proton, runtimes).
const IGNORED: &[u32] = &[228980, 1070560, 1391110, 1628350];

/// Lê as bibliotecas a partir da pasta da Steam (ex.: C:\Program Files (x86)\Steam).
pub fn library_dirs(steam_root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let file = steam_root.join("steamapps").join("libraryfolders.vdf");
    let doc = vdf::parse(&std::fs::read_to_string(&file)?)?;
    let mut dirs = vec![steam_root.to_path_buf()];
    if let Some(root) = doc.get("libraryfolders") {
        for (_, lib) in root.entries() {
            if let Some(p) = lib.str("path") {
                let p = PathBuf::from(p);
                if !dirs.iter().any(|d| same_path(d, &p)) {
                    dirs.push(p);
                }
            }
        }
    }
    Ok(dirs)
}

pub fn scan(steam_root: &Path) -> anyhow::Result<Vec<Game>> {
    let mut games = Vec::new();
    for lib in library_dirs(steam_root)? {
        let Ok(rd) = std::fs::read_dir(lib.join("steamapps")) else {
            continue;
        };
        for entry in rd.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            if let Some(g) = read_manifest(&entry.path()) {
                games.push(g);
            }
        }
    }
    // A mesma pasta pode aparecer duas vezes: tira repetidos pela chave.
    games.sort_by(|a, b| a.key.0.cmp(&b.key.0));
    games.dedup_by(|a, b| a.key == b.key);
    games.sort_by_key(|g| g.title.to_lowercase());
    Ok(games)
}

fn read_manifest(path: &Path) -> Option<Game> {
    let doc = vdf::parse(&std::fs::read_to_string(path).ok()?).ok()?;
    let state = doc.get("AppState")?;
    let app_id: u32 = state.str("appid")?.parse().ok()?;
    if IGNORED.contains(&app_id) {
        return None;
    }
    let title = state.str("name")?.to_string();
    Some(Game::new(
        Origin::Steam,
        "steam",
        title,
        Launch::Steam { app_id },
    ))
}

fn same_path(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        p.to_string_lossy()
            .to_lowercase()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_string()
    };
    n(a) == n(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_two_libraries() {
        let root = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let sa = root.path().join("steamapps");
        let sb = second.path().join("steamapps");
        std::fs::create_dir_all(&sa).unwrap();
        std::fs::create_dir_all(&sb).unwrap();
        let esc = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(
            sa.join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}",
                esc(root.path()),
                esc(second.path())
            ),
        )
        .unwrap();
        std::fs::write(
            sa.join("appmanifest_367520.acf"),
            r#""AppState" { "appid" "367520" "name" "Hollow Knight" }"#,
        )
        .unwrap();
        std::fs::write(
            sb.join("appmanifest_228980.acf"),
            r#""AppState" { "appid" "228980" "name" "Steamworks Common Redistributables" }"#,
        )
        .unwrap();
        std::fs::write(
            sb.join("appmanifest_620.acf"),
            r#""AppState" { "appid" "620" "name" "Portal 2" }"#,
        )
        .unwrap();

        let games = scan(root.path()).unwrap();
        let titles: Vec<_> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, vec!["Hollow Knight", "Portal 2"]);
    }
}
