//! Capas: busca no SteamGridDB e cache local em JPEG pequeno.

pub mod sgdb;

use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use rl_core::GameKey;

/// Tamanho guardado no cache: 2x o cartão em foco, proporção 2:3.
pub const COVER_W: u32 = 400;
pub const COVER_H: u32 = 600;

pub struct ArtCache {
    dir: PathBuf,
}

impl ArtCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Caminho da capa no cache; o nome vem da chave, sem caracteres inválidos.
    /// Capas escolhidas à mão ficam num arquivo próprio, que a busca nunca toca.
    pub fn cover_path(&self, key: &GameKey, manual: bool) -> PathBuf {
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
        let safe: String = safe.chars().take(150).collect();
        let suffix = if manual { "-manual" } else { "" };
        self.dir.join(format!("{safe}{suffix}.jpg"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Decodifica, corta para 2:3, reduz e grava como JPEG.
    pub fn store(&self, key: &GameKey, bytes: &[u8], manual: bool) -> anyhow::Result<PathBuf> {
        let img = image::load_from_memory(bytes)?;
        let img = img
            .resize_to_fill(COVER_W, COVER_H, FilterType::Lanczos3)
            .to_rgb8();
        std::fs::create_dir_all(&self.dir)?;
        let path = self.cover_path(key, manual);
        let tmp = path.with_extension("tmp");
        let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&img)?;
        drop(out);
        std::fs::rename(&tmp, &path)?;
        Ok(path)
    }

    pub fn store_file(&self, key: &GameKey, file: &Path) -> anyhow::Result<PathBuf> {
        self.store(key, &std::fs::read(file)?, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names_and_manual_suffix() {
        let c = ArtCache::new("cache");
        let k = GameKey("rom:d:/roms/a b.sfc".into());
        assert_eq!(
            c.cover_path(&k, false).file_name().unwrap(),
            "rom_d__roms_a_b_sfc.jpg"
        );
        assert_eq!(
            c.cover_path(&k, true).file_name().unwrap(),
            "rom_d__roms_a_b_sfc-manual.jpg"
        );
    }

    #[test]
    fn stores_resized_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let c = ArtCache::new(dir.path());
        let src = image::RgbImage::from_pixel(920, 430, image::Rgb([200, 20, 50]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(src)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let p = c.store(&GameKey("steam:1".into()), &png, false).unwrap();
        let back = image::open(&p).unwrap();
        assert_eq!((back.width(), back.height()), (COVER_W, COVER_H));
        assert!(std::fs::metadata(&p).unwrap().len() < 60_000);
    }

    #[test]
    fn rejects_garbage() {
        let dir = tempfile::tempdir().unwrap();
        let c = ArtCache::new(dir.path());
        assert!(c
            .store(&GameKey("x".into()), b"not an image", false)
            .is_err());
    }
}
