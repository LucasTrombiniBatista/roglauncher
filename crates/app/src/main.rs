#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gamepad;
mod library;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use rl_core::nav::{Command, Input, Nav, Screen};
use rl_core::{Catalog, EmulatorConfig, Game, Launch, Origin, Settings, SteamMode};
use rl_system::session::{Event, Session};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

slint::include_modules!();

/// Itens desenhados de cada lado do foco: a estante só cria o que aparece.
const WINDOW: usize = 14;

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
    [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.join("steamapps").is_dir())
}

/// Na primeira vez, monta emuladores.toml a partir das pastas do EmuDeck.
fn load_or_detect_emulators(path: &std::path::Path) -> anyhow::Result<EmulatorConfig> {
    if path.exists() {
        return EmulatorConfig::load(path);
    }
    use rl_sources::emudeck;
    let (Some(root), Some(dir)) = (
        emudeck::find_emulation_root(),
        emudeck::default_emulators_dir(),
    ) else {
        return Ok(EmulatorConfig::default());
    };
    let (cfg, _missing) = emudeck::detect(&root, &dir);
    if !cfg.systems.is_empty() {
        cfg.save(path)?;
    }
    Ok(cfg)
}

struct Playing {
    key: rl_core::GameKey,
    session: Session,
    started_unix: i64,
}

struct App {
    catalog: Option<Catalog>,
    emus: EmulatorConfig,
    steam: SteamMode,
    games: Vec<Game>,
    rows: Vec<library::Row>,
    nav: Nav,
    status: String,
    error: String,
    playing: Option<Playing>,
}

impl App {
    fn reload(&mut self) {
        if let Some(c) = &self.catalog {
            self.games = c.shelf().unwrap_or_default();
        }
        let recent: Vec<usize> = match &self.catalog {
            Some(c) => c
                .recent(12)
                .unwrap_or_default()
                .iter()
                .filter_map(|r| self.games.iter().position(|g| g.key == r.key))
                .collect(),
            None => Vec::new(),
        };
        self.rows = library::build_rows(&self.games, &recent, &self.emus);
        self.nav
            .set_rows(self.rows.iter().map(|r| r.games.len()).collect());
    }

    fn game_at(&self, row: usize, item: usize) -> Option<usize> {
        self.rows.get(row)?.games.get(item).copied()
    }

    fn handle(&mut self, input: Input) {
        if self.playing.is_some() {
            return;
        }
        self.status.clear();
        match self.nav.input(input) {
            Command::None => {}
            Command::ToggleFavorite { row, item } => {
                let Some(i) = self.game_at(row, item) else {
                    return;
                };
                let g = &mut self.games[i];
                g.favorite = !g.favorite;
                if let Some(c) = &self.catalog {
                    let _ = c.set_favorite(&g.key, g.favorite);
                }
                let recent = self.rows[0].games.clone();
                self.rows = library::build_rows(&self.games, &recent, &self.emus);
                self.nav
                    .set_rows(self.rows.iter().map(|r| r.games.len()).collect());
            }
            Command::Launch { row, item } => {
                let Some(i) = self.game_at(row, item) else {
                    return;
                };
                self.launch(i);
            }
        }
    }

    fn launch(&mut self, i: usize) {
        let g = self.games[i].clone();
        let steam_app = match g.launch {
            Launch::Steam { app_id } => Some(app_id),
            _ => None,
        };
        let result = rl_system::plan(&g, &self.emus, self.steam)
            .and_then(|p| rl_system::execute(&p, steam_app));
        match result {
            Ok(session) => {
                let started_unix = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                self.playing = Some(Playing {
                    key: g.key,
                    session,
                    started_unix,
                });
                self.nav.screen = Screen::Library;
            }
            Err(e) => {
                self.error = e.to_string();
                self.nav.show_error();
            }
        }
    }

    /// Chamado de tempos em tempos: percebe o fim do jogo e volta ao foco.
    fn poll_session(&mut self) -> bool {
        let Some(p) = &mut self.playing else {
            return false;
        };
        match p.session.poll() {
            Event::Running => false,
            Event::Ended { seconds } => {
                if let Some(c) = &self.catalog {
                    let _ = c.record_play(&p.key, p.started_unix, seconds as i64);
                }
                self.playing = None;
                self.reload();
                true
            }
            Event::NeverStarted => {
                self.playing = None;
                self.status = "A Steam não abriu o jogo.".into();
                true
            }
        }
    }

    fn playing_title(&self) -> String {
        let Some(p) = &self.playing else {
            return String::new();
        };
        self.games
            .iter()
            .find(|g| g.key == p.key)
            .map(|g| g.title.clone())
            .unwrap_or_default()
    }

    fn push(&self, ui: &MainWindow) {
        let rows: Vec<RowItem> = self
            .rows
            .iter()
            .map(|r| RowItem {
                name: r.name.as_str().into(),
                count: r.games.len() as i32,
            })
            .collect();
        ui.set_rows(ModelRc::new(VecModel::from(rows)));
        ui.set_row_index(self.nav.row() as i32);

        let row = self
            .rows
            .get(self.nav.row())
            .map(|r| r.games.as_slice())
            .unwrap_or(&[]);
        let sel = self.nav.item();
        let start = sel.saturating_sub(WINDOW);
        let end = (sel + WINDOW + 1).min(row.len());
        let item = |i: usize| {
            let g = &self.games[i];
            GameItem {
                title: g.title.as_str().into(),
                system: library::system_name(&g.system, &self.emus).into(),
                tint: library::tint(&g.title),
                favorite: g.favorite,
            }
        };
        let visible: Vec<GameItem> = row[start.min(end)..end].iter().map(|&i| item(i)).collect();
        ui.set_items(ModelRc::new(VecModel::from(visible)));
        ui.set_item_index((sel - start) as i32);
        ui.set_item_total(row.len() as i32);
        ui.set_item_number(sel as i32 + 1);
        if let Some(&i) = row.get(sel) {
            ui.set_current(item(i));
        }
        ui.set_empty(self.nav.is_empty());
        ui.set_screen(match self.nav.screen {
            Screen::Library => 0,
            Screen::Detail => 1,
            Screen::QuickMenu => 2,
            Screen::Error => 3,
        });
        ui.set_status(SharedString::from(self.status.as_str()));
        ui.set_error_text(SharedString::from(self.error.as_str()));
        ui.set_launching(self.playing_title().into());
    }
}

fn parse_input(k: &str) -> Option<Input> {
    Some(match k {
        "left" => Input::Left,
        "right" => Input::Right,
        "up" => Input::Up,
        "down" => Input::Down,
        "a" => Input::Accept,
        "b" => Input::Back,
        "y" => Input::Favorite,
        "lb" => Input::PageLeft,
        "rb" => Input::PageRight,
        "start" => Input::Menu,
        _ => return None,
    })
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let fake = args
        .iter()
        .position(|a| a == "--falsos")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse().ok());
    let windowed = args.iter().any(|a| a == "--janela");

    let p = paths()?;
    let settings = Settings::load(&p.settings)?;
    if !p.settings.exists() {
        settings.save(&p.settings)?;
    }
    let emus = load_or_detect_emulators(&p.emulators)?;

    let (catalog, games) = match fake {
        Some(n) => (None, library::fake(n)),
        None => {
            let mut c = Catalog::open(&p.db)?;
            if let Some(root) = steam_root() {
                if let Ok(found) = rl_sources::steam::scan(&root) {
                    c.merge_scan(Origin::Steam, &found)?;
                }
            }
            c.merge_scan(Origin::Rom, &rl_sources::roms::scan(&emus))?;
            (Some(c), Vec::new())
        }
    };

    let mut app = App {
        catalog,
        emus,
        steam: settings.steam,
        games,
        rows: Vec::new(),
        nav: Nav::new(Vec::new()),
        status: String::new(),
        error: String::new(),
        playing: None,
    };
    if app.catalog.is_some() {
        app.reload();
    } else {
        app.rows = library::build_rows(&app.games, &[], &app.emus);
        app.nav
            .set_rows(app.rows.iter().map(|r| r.games.len()).collect());
    }

    let ui = MainWindow::new()?;
    if !windowed {
        ui.window().set_fullscreen(true);
    }
    app.push(&ui);
    let app = Rc::new(RefCell::new(app));

    let handle: Rc<dyn Fn(Input)> = {
        let app = app.clone();
        let weak = ui.as_weak();
        Rc::new(move |input| {
            let Some(ui) = weak.upgrade() else { return };
            let mut a = app.borrow_mut();
            a.handle(input);
            a.push(&ui);
        })
    };

    {
        let handle = handle.clone();
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_key(move |k| {
            if k == "armoury" {
                if let Err(e) = rl_system::open_armoury_crate() {
                    if let Some(ui) = weak.upgrade() {
                        let mut a = app.borrow_mut();
                        a.status = e.to_string();
                        a.push(&ui);
                    }
                }
                return;
            }
            if let Some(i) = parse_input(&k) {
                handle(i);
            }
        });
    }

    // Fim do jogo: grava o tempo jogado e traz o launcher de volta.
    let session_timer = slint::Timer::default();
    {
        let app = app.clone();
        let weak = ui.as_weak();
        session_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(500),
            move || {
                let Some(ui) = weak.upgrade() else { return };
                let mut a = app.borrow_mut();
                if a.poll_session() {
                    a.push(&ui);
                    drop(a);
                    rl_system::window::bring_to_front(gamepad::WINDOW_TITLE);
                }
            },
        );
    }

    let _pad = gamepad::start(ui.as_weak(), settings.hotkey.clone(), handle);
    ui.run()?;
    Ok(())
}
