use std::path::PathBuf;

/// De onde o jogo veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    Steam,
    Rom,
    Manual,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Steam => "steam",
            Origin::Rom => "rom",
            Origin::Manual => "manual",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "steam" => Some(Origin::Steam),
            "rom" => Some(Origin::Rom),
            "manual" => Some(Origin::Manual),
            _ => None,
        }
    }
}

/// Como abrir o jogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// `steam://rungameid/<appid>`
    Steam { app_id: u32 },
    /// ROM aberta pelo emulador do sistema.
    Rom { path: PathBuf },
    /// Executável próprio, com argumentos.
    Exe { path: PathBuf, args: Vec<String> },
    /// Link aberto pelo Windows (Epic, Xbox, URL).
    Link { url: String },
}

/// Identidade estável: origem + AppID ou caminho.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameKey(pub String);

impl GameKey {
    pub fn for_launch(origin: Origin, launch: &Launch) -> Self {
        let id = match launch {
            Launch::Steam { app_id } => app_id.to_string(),
            Launch::Rom { path } | Launch::Exe { path, .. } => {
                path.to_string_lossy().to_lowercase().replace('\\', "/")
            }
            Launch::Link { url } => url.clone(),
        };
        GameKey(format!("{}:{}", origin.as_str(), id))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub key: GameKey,
    pub origin: Origin,
    /// Sistema ou coleção: "steam", "ps2", "snes", "pc"...
    pub system: String,
    pub title: String,
    pub launch: Launch,
    pub favorite: bool,
    pub available: bool,
    pub hidden: bool,
}

impl Game {
    pub fn new(
        origin: Origin,
        system: impl Into<String>,
        title: impl Into<String>,
        launch: Launch,
    ) -> Self {
        Self {
            key: GameKey::for_launch(origin, &launch),
            origin,
            system: system.into(),
            title: title.into(),
            launch,
            favorite: false,
            available: true,
            hidden: false,
        }
    }
}
