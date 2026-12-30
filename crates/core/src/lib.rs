//! Modelo, catálogo (SQLite) e configuração de emuladores.

pub mod args;
pub mod catalog;
pub mod emulators;
pub mod model;
pub mod nav;
pub mod settings;

pub use catalog::Catalog;
pub use emulators::{EmulatorConfig, SystemConfig};
pub use model::{Game, GameKey, Launch, Origin};
pub use settings::{HoldAction, HoldTracker, Hotkey, PadButton, Settings, SteamMode};
