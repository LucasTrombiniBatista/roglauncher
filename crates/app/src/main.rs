#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod admin;
mod gamepad;
mod library;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use admin::{Admin, Effect, FieldKind, Tab};
use rl_core::nav::{Command, Input, Nav, Screen};
use rl_core::{Catalog, EmulatorConfig, Game, GameKey, Launch, Origin, Settings, SteamMode};
use rl_system::session::{Event, Session};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

slint::include_modules!();

/// Itens desenhados de cada lado do foco: a estante só cria o que aparece.
const WINDOW: usize = 14;
/// Linhas visíveis nas listas de Configurações.
const LIST_ROWS: usize = 8;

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
fn load_or_detect_emulators(path: &Path) -> anyhow::Result<EmulatorConfig> {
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

/// Varre Steam e ROMs numa thread, com a própria conexão ao banco.
fn scan_in_background(db: PathBuf, emus: EmulatorConfig) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let run = || -> anyhow::Result<()> {
            let mut c = Catalog::open(&db)?;
            if let Some(root) = steam_root() {
                c.merge_scan(Origin::Steam, &rl_sources::steam::scan(&root)?)?;
            }
            c.merge_scan(Origin::Rom, &rl_sources::roms::scan(&emus))?;
            Ok(())
        };
        let _ = tx.send(run().map_err(|e| e.to_string()));
    });
    rx
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

struct Playing {
    key: Option<GameKey>,
    title: String,
    session: Session,
    started_unix: i64,
}

struct App {
    paths: Paths,
    catalog: Option<Catalog>,
    emus: EmulatorConfig,
    steam: SteamMode,
    games: Vec<Game>,
    /// Todos os jogos, inclusive ocultos, para a aba de cadastro.
    all_games: Vec<Game>,
    rows: Vec<library::Row>,
    nav: Nav,
    admin: Admin,
    status: String,
    error: String,
    playing: Option<Playing>,
    scan: Option<mpsc::Receiver<Result<(), String>>>,
}

impl App {
    fn reload(&mut self) {
        if let Some(c) = &self.catalog {
            self.games = c.shelf().unwrap_or_default();
            self.all_games = c.all().unwrap_or_default();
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

    fn start_scan(&mut self) {
        if self.catalog.is_some() && self.scan.is_none() {
            self.scan = Some(scan_in_background(self.paths.db.clone(), self.emus.clone()));
        }
    }

    /// Devolve true quando a varredura terminou e a tela precisa atualizar.
    fn poll_scan(&mut self) -> bool {
        let Some(rx) = &self.scan else { return false };
        match rx.try_recv() {
            Ok(result) => {
                self.scan = None;
                if let Err(e) = result {
                    self.status = format!("Falha ao procurar jogos: {e}");
                }
                self.reload();
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.scan = None;
                true
            }
        }
    }

    fn game_at(&self, row: usize, item: usize) -> Option<usize> {
        self.rows.get(row)?.games.get(item).copied()
    }

    fn handle(&mut self, input: Input) {
        if self.playing.is_some() {
            return;
        }
        self.status.clear();
        if self.nav.screen == Screen::Admin {
            let effect = self.admin.input(input, &self.all_games, &self.emus);
            self.apply(effect);
            return;
        }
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
                if let Some(i) = self.game_at(row, item) {
                    let g = self.games[i].clone();
                    self.launch(&g);
                }
            }
            Command::MenuItem(0) => {
                self.admin = Admin::default();
                self.nav.screen = Screen::Admin;
            }
            Command::MenuItem(_) => {
                if let Err(e) = rl_system::open_armoury_crate() {
                    self.status = e.to_string();
                }
            }
        }
    }

    /// Executa o que a tela de Configurações pediu.
    fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::None | Effect::EditText => {}
            Effect::Close => {
                self.nav.screen = Screen::Library;
                self.reload();
            }
            Effect::Pick { folder } => {
                let dlg = rfd::FileDialog::new();
                let picked = if folder {
                    dlg.pick_folder()
                } else {
                    dlg.pick_file()
                };
                if let Some(p) = picked {
                    self.admin.picked(p);
                }
            }
            Effect::SaveGame { mut game, replaces } => {
                let Some(c) = &self.catalog else { return };
                if let Some(old) = &replaces {
                    game.favorite = self.all_games.iter().any(|g| &g.key == old && g.favorite);
                    if *old != game.key {
                        let _ = c.remove_manual(old);
                    }
                }
                match c.upsert_manual(&game) {
                    Ok(()) => self.admin.message = format!("{} salvo.", game.title),
                    Err(e) => self.admin.message = e.to_string(),
                }
                self.reload();
            }
            Effect::DeleteGame(key) => {
                if let Some(c) = &self.catalog {
                    let _ = c.remove_manual(&key);
                }
                self.admin.message = "Jogo excluído.".into();
                self.reload();
                self.admin.focus = 0;
            }
            Effect::ToggleHidden(key) => {
                let hidden = self
                    .all_games
                    .iter()
                    .find(|g| g.key == key)
                    .map(|g| !g.hidden)
                    .unwrap_or(false);
                if let Some(c) = &self.catalog {
                    let _ = c.set_hidden(&key, hidden);
                }
                self.admin.message = if hidden {
                    "Oculto da estante."
                } else {
                    "De volta à estante."
                }
                .into();
                self.reload();
            }
            Effect::SaveEmulator { id, cfg, replaces } => {
                if let Some(old) = replaces {
                    self.emus.systems.remove(&old);
                }
                self.emus.systems.insert(id, cfg);
                self.save_emulators("Sistema salvo. Procurando ROMs…");
            }
            Effect::DeleteEmulator(id) => {
                self.emus.systems.remove(&id);
                self.admin.focus = 0;
                self.save_emulators("Sistema excluído.");
            }
            Effect::TestEmulator(cfg) => {
                let mut one = EmulatorConfig::default();
                one.systems.insert("teste".into(), cfg.clone());
                match rl_sources::roms::scan(&one).into_iter().next() {
                    None => self.admin.message = "Nenhuma ROM com essas extensões na pasta.".into(),
                    Some(g) => {
                        let Launch::Rom { path } = &g.launch else {
                            return;
                        };
                        let plan = rl_system::Plan::Run {
                            program: cfg.executable.clone(),
                            args: cfg.args_for(path),
                        };
                        match rl_system::execute(&plan, None) {
                            Ok(session) => {
                                self.playing = Some(Playing {
                                    key: None,
                                    title: g.title,
                                    session,
                                    started_unix: unix_now(),
                                })
                            }
                            Err(e) => self.admin.message = e.to_string(),
                        }
                    }
                }
            }
        }
    }

    fn save_emulators(&mut self, ok: &str) {
        match self.emus.save(&self.paths.emulators) {
            Ok(()) => {
                self.admin.message = ok.into();
                self.start_scan();
            }
            Err(e) => self.admin.message = format!("Não deu para salvar emuladores.toml: {e}"),
        }
    }

    fn launch(&mut self, g: &Game) {
        let steam_app = match g.launch {
            Launch::Steam { app_id } => Some(app_id),
            _ => None,
        };
        let result = rl_system::plan(g, &self.emus, self.steam)
            .and_then(|p| rl_system::execute(&p, steam_app));
        match result {
            Ok(session) => {
                self.playing = Some(Playing {
                    key: Some(g.key.clone()),
                    title: g.title.clone(),
                    session,
                    started_unix: unix_now(),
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
                if let (Some(c), Some(key)) = (&self.catalog, &p.key) {
                    let _ = c.record_play(key, p.started_unix, seconds as i64);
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
        ui.set_item_index(sel.saturating_sub(start) as i32);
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
            Screen::Admin => 4,
        });
        ui.set_menu_index(self.nav.menu_focus as i32);
        let status = if self.status.is_empty() && self.scan.is_some() {
            "Procurando jogos…"
        } else {
            &self.status
        };
        ui.set_status(SharedString::from(status));
        ui.set_error_text(SharedString::from(self.error.as_str()));
        ui.set_launching(
            self.playing
                .as_ref()
                .map(|p| p.title.as_str())
                .unwrap_or("")
                .into(),
        );
        self.push_admin(ui);
    }

    fn push_admin(&self, ui: &MainWindow) {
        let a = &self.admin;
        ui.set_admin_tab(if a.tab == Tab::Games { 0 } else { 1 });
        ui.set_admin_filter(a.filter.label().into());
        let all = a.rows(&self.all_games, &self.emus);
        let start = a
            .focus
            .saturating_sub(LIST_ROWS / 2)
            .min(all.len().saturating_sub(LIST_ROWS));
        let shown: Vec<AdminRow> = all
            .iter()
            .skip(start)
            .take(LIST_ROWS)
            .map(|r| AdminRow {
                title: r.title.as_str().into(),
                detail: r.detail.as_str().into(),
                warn: r.warn,
            })
            .collect();
        ui.set_admin_rows(ModelRc::new(VecModel::from(shown)));
        ui.set_admin_focus((a.focus - start) as i32);
        ui.set_admin_count((all.len() - 1) as i32);
        ui.set_admin_message(a.message.as_str().into());
        match &a.form {
            None => ui.set_form_open(false),
            Some(f) => {
                ui.set_form_open(true);
                ui.set_form_title(f.title().into());
                let fields: Vec<FormField> = f
                    .fields
                    .iter()
                    .map(|x| FormField {
                        label: x.label.into(),
                        value: x.display().into(),
                        kind: match x.kind {
                            FieldKind::Text => 0,
                            FieldKind::Choice(_) => 1,
                            FieldKind::File { .. } => 2,
                            FieldKind::Button => 3,
                        },
                    })
                    .collect();
                ui.set_form_fields(ModelRc::new(VecModel::from(fields)));
                ui.set_form_focus(f.focus as i32);
                ui.set_editing(f.editing);
            }
        }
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

    // Abre pelo catálogo salvo; a varredura roda depois, em segundo plano.
    let (catalog, games) = match fake {
        Some(n) => (None, library::fake(n)),
        None => (Some(Catalog::open(&p.db)?), Vec::new()),
    };
    let mut app = App {
        paths: p,
        catalog,
        emus,
        steam: settings.steam,
        all_games: games.clone(),
        games,
        rows: Vec::new(),
        nav: Nav::new(Vec::new()),
        admin: Admin::default(),
        status: String::new(),
        error: String::new(),
        playing: None,
        scan: None,
    };
    if app.catalog.is_some() {
        app.reload();
        app.start_scan();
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
            // Com a caixa de texto aberta, Ⓐ confirma e Ⓑ cancela.
            if a.admin.is_editing() {
                match input {
                    Input::Accept => a.admin.commit_text(&ui.get_edit_text()),
                    Input::Back => a.admin.cancel_text(),
                    _ => return,
                }
                a.push(&ui);
                ui.invoke_refocus();
                return;
            }
            a.handle(input);
            let started_edit = a.admin.is_editing();
            if started_edit {
                let value = a
                    .admin
                    .form
                    .as_ref()
                    .map(|f| f.focused().value.clone())
                    .unwrap_or_default();
                ui.set_edit_text(value.into());
            }
            a.push(&ui);
            if started_edit {
                rl_system::open_touch_keyboard();
            }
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
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_commit_edit(move |text| {
            let Some(ui) = weak.upgrade() else { return };
            let mut a = app.borrow_mut();
            a.admin.commit_text(&text);
            a.push(&ui);
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_cancel_edit(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut a = app.borrow_mut();
            a.admin.cancel_text();
            a.push(&ui);
        });
    }

    // Fim do jogo e fim da varredura.
    let poll_timer = slint::Timer::default();
    {
        let app = app.clone();
        let weak = ui.as_weak();
        poll_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(500),
            move || {
                let Some(ui) = weak.upgrade() else { return };
                let mut a = app.borrow_mut();
                let scanned = a.poll_scan();
                let ended = a.poll_session();
                if scanned || ended {
                    a.push(&ui);
                }
                drop(a);
                if ended {
                    rl_system::window::bring_to_front(gamepad::WINDOW_TITLE);
                }
            },
        );
    }

    let _pad = gamepad::start(ui.as_weak(), settings.hotkey.clone(), handle);
    ui.run()?;
    Ok(())
}
