//! Monta as fileiras da estante a partir do catálogo.

use rl_core::{EmulatorConfig, Game, Origin};

pub struct Row {
    pub name: String,
    pub games: Vec<usize>,
}

/// Recentes, Favoritos e depois um sistema por fileira.
pub fn build_rows(games: &[Game], recent: &[usize], emus: &EmulatorConfig) -> Vec<Row> {
    let mut rows = vec![
        Row {
            name: "Recentes".into(),
            games: recent.to_vec(),
        },
        Row {
            name: "Favoritos".into(),
            games: (0..games.len()).filter(|&i| games[i].favorite).collect(),
        },
    ];
    let mut systems: Vec<&str> = games.iter().map(|g| g.system.as_str()).collect();
    systems.sort();
    systems.dedup();
    // Steam e PC primeiro, depois os consoles em ordem de nome.
    systems.sort_by_key(|s| (!matches!(*s, "steam" | "pc"), system_name(s, emus)));
    for s in systems {
        rows.push(Row {
            name: system_name(s, emus),
            games: (0..games.len()).filter(|&i| games[i].system == s).collect(),
        });
    }
    rows
}

pub fn system_name(id: &str, emus: &EmulatorConfig) -> String {
    if let Some(s) = emus.systems.get(id) {
        return s.name.clone();
    }
    match id {
        "steam" => "Steam".into(),
        "pc" => "PC".into(),
        other => other.to_uppercase(),
    }
}

/// Cor estável por título enquanto as capas não chegam (etapa 3).
pub fn tint(title: &str) -> slint::Color {
    const PALETTE: [(u8, u8, u8); 6] = [
        (0xD1, 0x15, 0x36),
        (0x8C, 0x1C, 0x3A),
        (0x5A, 0x2A, 0x4A),
        (0x7A, 0x3B, 0x2E),
        (0x3E, 0x2A, 0x5C),
        (0xA8, 0x45, 0x30),
    ];
    let h = title
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let (r, g, b) = PALETTE[h as usize % PALETTE.len()];
    slint::Color::from_rgb_u8(r, g, b)
}

/// Biblioteca falsa para medir desempenho: `--falsos 500`.
pub fn fake(n: usize) -> Vec<Game> {
    use rl_core::Launch;
    const SYS: [&str; 8] = ["steam", "ps2", "snes", "gba", "psx", "gc", "n64", "nds"];
    (0..n)
        .map(|i| {
            let mut g = Game::new(
                Origin::Manual,
                SYS[i % SYS.len()],
                format!("Jogo de teste {i:03}"),
                Launch::Link {
                    url: format!("https://example.com/{i}"),
                },
            );
            g.favorite = i % 17 == 0;
            g
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_order_and_counts() {
        let games = fake(16);
        let rows = build_rows(&games, &[3, 1], &EmulatorConfig::default());
        let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names[..3], ["Recentes", "Favoritos", "Steam"]);
        assert_eq!(rows[0].games, vec![3, 1]);
        assert_eq!(rows[1].games, vec![0]);
        assert_eq!(
            rows.iter().skip(2).map(|r| r.games.len()).sum::<usize>(),
            16
        );
    }
}
