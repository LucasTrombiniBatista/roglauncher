//! Modelo, catálogo (SQLite) e configuração de emuladores.

pub mod catalog;
pub mod emulators;
pub mod model;

pub use catalog::Catalog;
pub use emulators::{EmulatorConfig, SystemConfig};
pub use model::{Game, GameKey, Launch, Origin};
