//! Aparência: tema, cores, fonte, tamanho do texto, layout e animações.
//! As cores secundárias saem da cor principal e do fundo, com contraste corrigido.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ThemeSettings {
    pub accent: String,
    pub background: String,
    pub font: String,
    pub text_size: TextSize,
    pub layout: Layout,
    pub animations: bool,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            accent: "#D11536".into(),
            background: "#2A0710".into(),
            font: FONTS[0].into(),
            text_size: TextSize::Medium,
            layout: Layout::Shelf,
            animations: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Small,
    Medium,
    Large,
}

impl TextSize {
    pub fn scale(self) -> f32 {
        match self {
            TextSize::Small => 0.9,
            TextSize::Medium => 1.0,
            TextSize::Large => 1.15,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Lombadas em pé, a do foco mostra a capa.
    Shelf,
    /// Todas as capas de frente, numa fileira.
    Row,
}

/// Fontes que já vêm no Windows 11.
pub const FONTS: [&str; 3] = ["Segoe UI", "Bahnschrift", "Consolas"];

/// Temas prontos: nome, cor principal, fundo.
pub const PRESETS: [(&str, &str, &str); 5] = [
    ("Carmim", "#D11536", "#2A0710"),
    ("Estante", "#E86A33", "#3A2A1C"),
    ("Neon", "#FF2D55", "#1A1020"),
    ("Oceano", "#5FA8FF", "#14213D"),
    ("Menta", "#2DD4BF", "#0F2A2E"),
];

/// Cores principais oferecidas no controle.
pub const ACCENTS: [&str; 12] = [
    "#D11536", "#FF2D55", "#E86A33", "#F5A524", "#E8D44D", "#7BD148", "#2DD4BF", "#5FA8FF",
    "#4F6BFF", "#9B5CF6", "#E255C8", "#F5EAEC",
];

/// Fundos oferecidos no controle; todos escuros, para a tela do Ally.
pub const BACKGROUNDS: [&str; 8] = [
    "#2A0710", "#3A2A1C", "#1A1020", "#14213D", "#0F2A2E", "#1B1B1F", "#22301A", "#2B1838",
];

impl ThemeSettings {
    pub fn preset_name(&self) -> Option<&'static str> {
        PRESETS
            .iter()
            .find(|(_, a, b)| {
                a.eq_ignore_ascii_case(&self.accent) && b.eq_ignore_ascii_case(&self.background)
            })
            .map(|(n, _, _)| *n)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(hex: &str) -> Option<Rgb> {
        let h = hex.trim().trim_start_matches('#');
        if h.len() != 6 {
            return None;
        }
        let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Rgb(p(0)?, p(2)?, p(4)?))
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    fn scale(self, k: f32) -> Rgb {
        let f = |c: u8| (c as f32 * k).round().clamp(0.0, 255.0) as u8;
        Rgb(f(self.0), f(self.1), f(self.2))
    }

    fn mix(self, o: Rgb, t: f32) -> Rgb {
        let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(f(self.0, o.0), f(self.1, o.1), f(self.2, o.2))
    }

    /// Luminância relativa (WCAG).
    pub fn luminance(self) -> f32 {
        let ch = |c: u8| {
            let c = c as f32 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(self.0) + 0.7152 * ch(self.1) + 0.0722 * ch(self.2)
    }
}

pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (x, y) = (a.luminance(), b.luminance());
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Todas as cores que a interface usa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub accent: Rgb,
    pub accent_dark: Rgb,
    pub on_accent: Rgb,
    pub base: Rgb,
    pub room_center: Rgb,
    pub room_edge: Rgb,
    pub card: Rgb,
    pub panel: Rgb,
    pub shelf: Rgb,
    pub text: Rgb,
    pub text_soft: Rgb,
    pub muted: Rgb,
}

const WHITE: Rgb = Rgb(0xFF, 0xFF, 0xFF);
const INK: Rgb = Rgb(0x14, 0x10, 0x12);
const LIGHT_TEXT: Rgb = Rgb(0xF5, 0xEA, 0xEC);

impl Palette {
    pub fn derive(t: &ThemeSettings) -> Palette {
        let accent = Rgb::parse(&t.accent).unwrap_or(Rgb(0xD1, 0x15, 0x36));
        let bg = Rgb::parse(&t.background).unwrap_or(Rgb(0x2A, 0x07, 0x10));
        // Fundo claro demais vira escuro: a interface é pensada para tela escura.
        let bg = if bg.luminance() > 0.08 {
            bg.scale((0.08 / bg.luminance()).sqrt())
        } else {
            bg
        };
        let base = bg.scale(0.38);
        let card = bg.scale(0.6).mix(accent, 0.04);
        let text = LIGHT_TEXT;
        let on_accent = if contrast(WHITE, accent) >= contrast(INK, accent) {
            WHITE
        } else {
            INK
        };
        let mut muted = text.mix(base, 0.45);
        // Texto apagado ainda legível sobre os cartões.
        while contrast(muted, card) < 4.5 {
            muted = muted.mix(text, 0.2);
        }
        Palette {
            accent,
            accent_dark: accent.scale(0.35),
            on_accent,
            base,
            room_center: bg,
            room_edge: bg.scale(0.18),
            card,
            panel: bg.scale(0.85).mix(accent, 0.1),
            shelf: bg.mix(accent, 0.12),
            text,
            text_soft: text.mix(base, 0.25),
            muted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        assert_eq!(Rgb::parse("#d11536").unwrap().hex(), "#D11536");
        assert!(Rgb::parse("zz").is_none());
    }

    #[test]
    fn every_combination_is_readable() {
        for a in ACCENTS {
            for b in BACKGROUNDS {
                let t = ThemeSettings {
                    accent: a.into(),
                    background: b.into(),
                    ..Default::default()
                };
                let p = Palette::derive(&t);
                assert!(contrast(p.text, p.card) >= 7.0, "{a} {b}");
                assert!(contrast(p.muted, p.card) >= 4.5, "{a} {b}");
                assert!(contrast(p.on_accent, p.accent) >= 3.0, "{a} {b}");
            }
        }
    }

    #[test]
    fn light_accent_gets_dark_text_and_light_background_is_darkened() {
        let t = ThemeSettings {
            accent: "#E8D44D".into(),
            background: "#FFFFFF".into(),
            ..Default::default()
        };
        let p = Palette::derive(&t);
        assert_eq!(p.on_accent, INK);
        assert!(p.room_center.luminance() <= 0.081);
        assert!(contrast(p.text, p.base) >= 7.0);
    }

    #[test]
    fn presets_are_named() {
        assert_eq!(ThemeSettings::default().preset_name(), Some("Carmim"));
        let t = ThemeSettings {
            accent: "#123456".into(),
            ..Default::default()
        };
        assert_eq!(t.preset_name(), None);
    }
}
