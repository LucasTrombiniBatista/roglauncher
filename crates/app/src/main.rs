#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gamepad;

use std::path::PathBuf;
use std::rc::Rc;

use rl_core::{Catalog, EmulatorConfig, Game, Origin, Settings};
use slint::{ModelRc, SharedString, VecModel};

slint::include_modules!();

struct Paths {
    db: PathBuf,
    emulators: PathBuf,
    settings: PathBuf,
}

fn paths() -> anyhow::Result<Paths> {
    let dirs = directories::ProjectDirs::from("", "", "RogLauncher")
        .ok_or_else(|| anyhow::anyhow!("pasta do usuário não encontrada"))?;
    Ok(Paths {
        db: dirs.data_dir().join("catalogo.db"),
        emulators: dirs.config_dir().join("emuladores.toml"),
        settings: dirs.config_dir().join("ajustes.toml"),
    })
}

fn steam_root() -> Option<PathBuf> {
    let candidates = [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"];
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.join("steamapps").is_dir())
}

fn refresh(catalog: &mut Catalog, emus: &EmulatorConfig) -> anyhow::Result<()> {
    if let Some(root) = steam_root() {
        if let Ok(found) = rl_sources::steam::scan(&root) {
            catalog.merge_scan(Origin::Steam, &found)?;
        }
    }
    catalog.merge_scan(Origin::Rom, &rl_sources::roms::scan(emus))?;
    Ok(())
}

/// Na primeira vez, monta emuladores.toml a partir das pastas do EmuDeck.
fn load_or_detect_emulators(path: &std::path::Path) -> anyhow::Result<EmulatorConfig> {
    if path.exists() {
        return EmulatorConfig::load(path);
    }
    use rl_sources::emudeck;
    let (Some(root), Some(emus_dir)) = (
        emudeck::find_emulation_root(),
        emudeck::default_emulators_dir(),
    ) else {
        return Ok(EmulatorConfig::default());
    };
    let (cfg, _missing) = emudeck::detect(&root, &emus_dir);
    if !cfg.systems.is_empty() {
        cfg.save(path)?;
    }
    Ok(cfg)
}

fn main() -> anyhow::Result<()> {
    let p = paths()?;
    let settings = Settings::load(&p.settings)?;
    if !p.settings.exists() {
        settings.save(&p.settings)?;
    }
    let emus = load_or_detect_emulators(&p.emulators)?;
    let mut catalog = Catalog::open(&p.db)?;
    refresh(&mut catalog, &emus)?;
    let games: Rc<Vec<Game>> = Rc::new(catalog.shelf()?);

    let ui = MainWindow::new()?;
    let items: Vec<GameItem> = games
        .iter()
        .map(|g| GameItem {
            title: g.title.as_str().into(),
            system: g.system.as_str().into(),
        })
        .collect();
    ui.set_games(ModelRc::new(VecModel::from(items)));

    let steam_mode = settings.steam;
    let weak = ui.as_weak();
    let list = games.clone();
    ui.on_launch(move |i| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(g) = list.get(i as usize) else {
            return;
        };
        let msg = match rl_system::plan(g, &emus, steam_mode).and_then(|pl| rl_system::execute(&pl))
        {
            Ok(()) => format!("Abrindo {}…", g.title),
            Err(e) => e.to_string(),
        };
        ui.set_status(SharedString::from(msg));
    });

    let weak = ui.as_weak();
    ui.on_open_armoury(move || {
        if let Err(e) = rl_system::open_armoury_crate() {
            if let Some(ui) = weak.upgrade() {
                ui.set_status(e.to_string().into());
            }
        }
    });

    let _pad = gamepad::start(ui.as_weak(), settings.hotkey.clone());
    ui.run()?;
    Ok(())
}
