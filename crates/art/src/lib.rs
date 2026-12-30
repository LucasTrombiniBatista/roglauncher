//! Capas: cache local. A busca no SteamGridDB entra na etapa 3.

use std::path::{Path, PathBuf};

use rl_core::GameKey;

pub struct ArtCache {
    dir: PathBuf,
}

impl ArtCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Caminho da capa no cache; o nome é derivado da chave, sem caracteres inválidos.
    pub fn cover_path(&self, key: &GameKey) -> PathBuf {
        let safe: String = key
            .0
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join(format!("{safe}.png"))
    }

    pub fn cover(&self, key: &GameKey) -> Option<PathBuf> {
        let p = self.cover_path(key);
        p.is_file().then_some(p)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names() {
        let c = ArtCache::new("cache");
        let p = c.cover_path(&GameKey("rom:d:/roms/a b.sfc".into()));
        assert_eq!(p.file_name().unwrap(), "rom_d__roms_a_b_sfc.png");
    }
}
