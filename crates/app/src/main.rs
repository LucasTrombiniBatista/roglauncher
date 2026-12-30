#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod admin;
mod covers;
mod gamepad;
mod library;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use admin::{Admin, CoverInfo, Effect, FieldKind};
use rl_core::nav::{menu, Command, Input, Nav, Screen};
use rl_core::theme::{Layout, Palette, ThemeSettings};
use rl_core::{log, Catalog, EmulatorConfig, Game, GameKey, Launch, Origin, Settings, SteamMode};
use rl_system::install;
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
    covers: PathBuf,
}

fn paths() -> anyhow::Result<Paths> {
    let dirs = directories::ProjectDirs::from("", "", "RogLauncher")
        .ok_or_else(|| anyhow::anyhow!("pasta do usuário não encontrada"))?;
    Ok(Paths {
        db: dirs.data_dir().join("catalogo.db"),
        emulators: dirs.config_dir().join("emuladores.toml"),
        settings: dirs.config_dir().join("ajustes.toml"),
        covers: dirs.data_dir().join("capas"),
    })
}

/// `--instalar`, `--desinstalar` e a oferta de instalar na primeira vez.
/// Devolve true quando o programa deve encerrar aqui.
fn setup_commands(args: &[String]) -> bool {
    let has = |f: &str| args.iter().any(|a| a == f);
    let value = |f: &str| {
        args.iter()
            .position(|a| a == f)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let title = "RogLauncher";

    if let (Some(dir), Some(pid)) = (value("--remover-pasta"), value("--pid")) {
        if let Err(e) = install::remove_dir_after(pid.parse().unwrap_or(0), Path::new(&dir)) {
            log::error(format!("remover pasta: {e}"));
        }
        return true;
    }

    if has("--desinstalar") {
        let ask = "Desinstalar o RogLauncher?\n\nSeus jogos, capas e ajustes ficam guardados.";
        if !install::message(title, ask, true) {
            return true;
        }
        match install::uninstall() {
            Ok(()) => {
                log::info("desinstalado");
                remove_own_folder();
                install::message(
                    title,
                    "RogLauncher desinstalado. O Windows volta a abrir como antes.\n\n\
                     Seus dados ficam em %APPDATA%\\RogLauncher; apague a pasta se não quiser mais.",
                    false,
                );
            }
            Err(e) => {
                install::message(title, &format!("Não deu para desinstalar: {e}"), false);
            }
        }
        return true;
    }

    let installed_here = installed_exe().is_some();
    let dev = has("--janela") || has("--falsos") || has("--sem-instalar");
    let first_time = !installed_here && !dev && !install::startup_enabled();
    if !(has("--instalar") || first_time) {
        return false;
    }
    let offer = "Instalar o RogLauncher para este usuário?\n\n\
                 Ele vai abrir sozinho ao entrar no Windows. Não precisa de administrador.";
    if !has("--instalar") && !install::message(title, offer, true) {
        // Seguir sem instalar: abre normalmente.
        return false;
    }
    match run_install() {
        Ok((exe, text)) => {
            log::info("instalado");
            if install::message(title, &format!("{text}\n\nAbrir o launcher agora?"), true) {
                let _ = std::process::Command::new(exe).spawn();
            }
        }
        Err(e) => {
            log::error(format!("instalar: {e}"));
            install::message(title, &format!("Não deu para instalar: {e}"), false);
        }
    }
    true
}

fn run_install() -> anyhow::Result<(PathBuf, String)> {
    let me = std::env::current_exe()?;
    let report = install::install(&me, env!("CARGO_PKG_VERSION"))?;
    let mut lines = vec!["Pronto:".to_string()];
    lines.extend(report.steps.iter().map(|s| format!("• {s}")));
    lines.push(match steam_root() {
        Some(_) => "• Steam encontrada".into(),
        None => "• Steam não encontrada; os jogos aparecem quando ela for instalada".into(),
    });
    let p = paths()?;
    let emus = load_or_detect_emulators(&p.emulators)?;
    lines.push(if emus.systems.is_empty() {
        "• EmuDeck não encontrado; dá para cadastrar emuladores em Configurações".into()
    } else {
        format!(
            "• EmuDeck: {} sistemas em emuladores.toml",
            emus.systems.len()
        )
    });
    if !p.settings.exists() {
        Settings::default().save(&p.settings)?;
    }
    Ok((report.exe, lines.join("\n")))
}

/// Caminho do programa quando ele roda da pasta de instalação.
fn installed_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = install::install_dir()?;
    exe.starts_with(&dir).then_some(exe)
}

/// O Windows não apaga um programa aberto: uma cópia temporária apaga a pasta depois.
fn remove_own_folder() {
    let (Ok(me), Some(dir)) = (std::env::current_exe(), install::install_dir()) else {
        return;
    };
    if !me.starts_with(&dir) {
        return;
    }
    let tmp = std::env::temp_dir().join("roglauncher-desinstalar.exe");
    if std::fs::copy(&me, &tmp).is_ok() {
        let _ = std::process::Command::new(&tmp)
            .arg("--remover-pasta")
            .arg(&dir)
            .arg("--pid")
            .arg(std::process::id().to_string())
            .spawn();
    }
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
    /// Capas gravadas no cache, por jogo.
    cover_paths: HashMap<GameKey, PathBuf>,
    /// Capas decodificadas: só as da janela visível ficam na memória.
    images: RefCell<HashMap<GameKey, slint::Image>>,
    worker: Option<covers::Worker>,
    cover_status: String,
    picker: Option<Picker>,
    device: DeviceState,
    /// Armoury Crate aberto pelo launcher: volta ao foco quando ele fecha.
    armoury: Option<ArmouryWatch>,
    levels_tick: std::time::Instant,
    /// Resposta da busca de atualização em segundo plano.
    update_rx: Option<mpsc::Receiver<UpdateResult>>,
    /// Versão nova baixada e conferida, esperando o jogo fechar.
    update_ready: Option<(String, PathBuf)>,
    settings: Settings,
    /// Aparência em prévia na tela de Personalização, ainda não salva.
    preview: Option<ThemeSettings>,
    /// Aparência já aplicada na interface, para não reaplicar a cada tecla.
    applied: RefCell<Option<ThemeSettings>>,
}

fn color(c: rl_core::theme::Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(c.0, c.1, c.2)
}

/// Passa a aparência para o `Theme` global da interface.
fn apply_theme(ui: &MainWindow, t: &ThemeSettings) {
    let p = Palette::derive(t);
    let th = ui.global::<Theme>();
    th.set_accent(color(p.accent));
    th.set_accent_dark(color(p.accent_dark));
    th.set_on_accent(color(p.on_accent));
    th.set_base(color(p.base));
    th.set_room_center(color(p.room_center));
    th.set_room_edge(color(p.room_edge));
    th.set_card(color(p.card));
    th.set_panel(color(p.panel));
    th.set_shelf(color(p.shelf));
    th.set_text(color(p.text));
    th.set_text_soft(color(p.text_soft));
    th.set_muted(color(p.muted));
    th.set_font(t.font.as_str().into());
    th.set_scale(t.text_size.scale());
    th.set_layout(if t.layout == Layout::Row { 1 } else { 0 });
    th.set_animations(t.animations);
}

/// Versão nova baixada (tag, caminho), nada novo, ou o erro.
type UpdateResult = Result<Option<(String, PathBuf)>, String>;

/// Função que grava um nível de 0 a 100.
type Setter = fn(u8) -> anyhow::Result<()>;

#[derive(Default)]
struct DeviceState {
    volume: Option<u8>,
    brightness: Option<u8>,
    battery: String,
    display: String,
    disk: String,
}

struct ArmouryWatch {
    seen: bool,
    since: std::time::Instant,
}

/// O Armoury Crate roda como app da Microsoft Store (janela no ApplicationFrameHost)
/// ou como programa comum, conforme a versão.
fn is_armoury(exe: &str) -> bool {
    let e = exe.to_ascii_lowercase();
    e.starts_with("armourycrate") || e == "applicationframehost.exe"
}

/// Troca manual de capa, aberta no detalhe com Ⓧ.
struct Picker {
    key: GameKey,
    options: Vec<(String, slint::Image)>,
    focus: usize,
    loading: bool,
}

fn image_from_bytes(bytes: &[u8]) -> Option<slint::Image> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        img.as_raw(),
        img.width(),
        img.height(),
    );
    Some(slint::Image::from_rgba8(buf))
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
        if let Some(c) = &self.catalog {
            self.cover_paths = c.covers().unwrap_or_default().into_iter().collect();
            self.admin.covers = CoverInfo {
                has_key: self.worker.is_some(),
                missing: c.missing_covers().map(|v| v.len()).unwrap_or(0),
            };
        }
    }

    /// Liga a busca de capas se houver chave salva.
    fn start_worker(&mut self) {
        if self.catalog.is_none() {
            return;
        }
        if let Some(key) = rl_system::secrets::read(rl_system::secrets::TARGET) {
            self.worker = Some(covers::Worker::start(
                key,
                self.paths.db.clone(),
                self.paths.covers.clone(),
            ));
            self.admin.covers.has_key = true;
        }
    }

    /// Respostas da busca de capas. Devolve true se a tela precisa atualizar.
    fn poll_covers(&mut self) -> bool {
        let Some(w) = &self.worker else { return false };
        let mut changed = false;
        while let Ok(done) = w.rx.try_recv() {
            changed = true;
            match done {
                covers::Done::Saved { key, path } => {
                    self.images.borrow_mut().remove(&key);
                    self.cover_paths.insert(key, path);
                    self.admin.covers.missing = self.admin.covers.missing.saturating_sub(1);
                }
                covers::Done::Progress { done, total } => {
                    self.cover_status = format!("Baixando capas {done} de {total}…");
                }
                covers::Done::Finished { saved } => {
                    self.cover_status = String::new();
                    if saved > 0 {
                        self.status = format!("{saved} capas novas.");
                    }
                }
                covers::Done::Candidates { key, options } => {
                    if let Some(p) = self.picker.as_mut().filter(|p| p.key == key) {
                        p.options = options
                            .into_iter()
                            .filter_map(|(c, bytes)| {
                                image_from_bytes(&bytes).map(|img| (c.url, img))
                            })
                            .collect();
                        p.loading = false;
                    }
                }
                covers::Done::Error(msg) => {
                    log::error(format!("capas: {msg}"));
                    self.cover_status = String::new();
                    if let Some(p) = &mut self.picker {
                        p.loading = false;
                    }
                    self.status = msg;
                }
            }
        }
        changed
    }

    fn open_picker(&mut self, g: &Game) {
        let Some(w) = &self.worker else {
            self.picker = Some(Picker {
                key: g.key.clone(),
                options: Vec::new(),
                focus: 0,
                loading: false,
            });
            self.status = "Sem chave do SteamGridDB: escolha um arquivo de imagem.".into();
            return;
        };
        let steam_app = match g.launch {
            Launch::Steam { app_id } => Some(app_id),
            _ => None,
        };
        w.send(covers::Job::Candidates {
            key: g.key.clone(),
            steam_app,
            title: g.title.clone(),
        });
        self.picker = Some(Picker {
            key: g.key.clone(),
            options: Vec::new(),
            focus: 0,
            loading: true,
        });
    }

    fn picker_input(&mut self, input: Input) {
        let Some(p) = &mut self.picker else { return };
        let last = p.options.len(); // a última opção é "Escolher arquivo"
        match input {
            Input::Left => p.focus = p.focus.saturating_sub(1),
            Input::Right => p.focus = (p.focus + 1).min(last),
            Input::Back | Input::Alt => self.picker = None,
            Input::Accept if p.focus < last => {
                let job = covers::Job::Pick {
                    key: p.key.clone(),
                    url: p.options[p.focus].0.clone(),
                };
                if let Some(w) = &self.worker {
                    w.send(job);
                    self.status = "Baixando a capa escolhida…".into();
                }
                self.picker = None;
            }
            Input::Accept => {
                let key = p.key.clone();
                self.picker = None;
                let file = rfd::FileDialog::new()
                    .add_filter("Imagem", &["png", "jpg", "jpeg", "webp"])
                    .pick_file();
                let (Some(file), Some(c)) = (file, &self.catalog) else {
                    return;
                };
                let cache = rl_art::ArtCache::new(&self.paths.covers);
                match cache.store_file(&key, &file).and_then(|path| {
                    c.set_cover(&key, &path, true, unix_now())?;
                    Ok(path)
                }) {
                    Ok(path) => {
                        self.images.borrow_mut().remove(&key);
                        self.cover_paths.insert(key, path);
                        self.status = "Capa trocada.".into();
                    }
                    Err(e) => self.status = format!("Imagem não aceita: {e}"),
                }
            }
            _ => {}
        }
    }

    /// Capa decodificada do jogo, carregada na primeira vez que aparece.
    fn cover_image(&self, key: &GameKey) -> Option<slint::Image> {
        if let Some(img) = self.images.borrow().get(key) {
            return Some(img.clone());
        }
        let img = slint::Image::load_from_path(self.cover_paths.get(key)?).ok()?;
        self.images.borrow_mut().insert(key.clone(), img.clone());
        Some(img)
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
                match &result {
                    Ok(()) => log::info("varredura concluída"),
                    Err(e) => {
                        log::error(format!("varredura: {e}"));
                        self.status = format!("Falha ao procurar jogos: {e}");
                    }
                }
                self.reload();
                if let Some(w) = &self.worker {
                    if self.admin.covers.missing > 0 {
                        w.send(covers::Job::Missing);
                    }
                }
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
        if self.picker.is_some() {
            self.picker_input(input);
            return;
        }
        if self.nav.screen == Screen::Admin {
            let effect = self.admin.input(input, &self.all_games, &self.emus);
            self.apply(effect);
            return;
        }
        let before = self.nav.screen;
        let command = self.nav.input(input);
        if self.nav.screen == Screen::QuickMenu && before != Screen::QuickMenu {
            self.refresh_device(true);
        }
        match command {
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
            Command::ChangeCover { row, item } => {
                if let Some(i) = self.game_at(row, item) {
                    let g = self.games[i].clone();
                    self.open_picker(&g);
                }
            }
            Command::MenuItem(menu::SETTINGS) => {
                let covers = self.admin.covers;
                self.admin = Admin {
                    covers,
                    theme: self.settings.theme.clone(),
                    startup: install::startup_enabled(),
                    update: self.admin.update.clone(),
                    ..Admin::default()
                };
                self.refresh_device(true);
                self.nav.screen = Screen::Admin;
            }
            Command::MenuItem(menu::ARMOURY) => self.open_armoury(),
            Command::MenuItem(menu::SUSPEND) => {
                self.nav.screen = Screen::Library;
                if let Err(e) = rl_system::device::suspend() {
                    self.status = e.to_string();
                }
            }
            Command::MenuItem(menu::SHUTDOWN) => {
                if let Err(e) = rl_system::device::shutdown() {
                    self.status = e.to_string();
                }
            }
            Command::MenuItem(_) => {}
            Command::MenuAdjust { item, delta } => self.adjust(item, delta),
        }
    }

    /// Volume e brilho pelas setas do menu rápido.
    fn adjust(&mut self, item: usize, delta: i32) {
        use rl_system::device;
        // Lê o valor atual: os botões do Ally podem ter mudado por fora.
        let (current, set): (Option<u8>, Setter) = if item == menu::VOLUME {
            (device::volume(), device::set_volume)
        } else {
            (device::brightness(), device::set_brightness)
        };
        let Some(cur) = current else {
            self.status = if item == menu::VOLUME {
                "Nenhuma saída de som encontrada."
            } else {
                "Esta tela não aceita ajuste de brilho pelo Windows."
            }
            .into();
            return;
        };
        let next = device::step_percent(cur, delta);
        match set(next) {
            Ok(()) if item == menu::VOLUME => self.device.volume = Some(next),
            Ok(()) => self.device.brightness = Some(next),
            Err(e) => self.status = format!("Não deu para ajustar: {e}"),
        }
    }

    /// Procura versão nova numa thread. Só a versão instalada se atualiza.
    fn check_update(&mut self, manual: bool) {
        if self.update_rx.is_some() || self.update_ready.is_some() {
            return;
        }
        let Some(exe) = installed_exe() else {
            self.admin.update = "só na versão instalada".into();
            return;
        };
        if !manual && !self.settings.auto_update {
            self.admin.update = "automática desligada em ajustes.toml".into();
            return;
        }
        self.admin.update = "procurando…".into();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let run = || -> anyhow::Result<Option<(String, PathBuf)>> {
                let up = rl_update::Updater::new();
                let Some(rel) = up.check(env!("CARGO_PKG_VERSION"))? else {
                    return Ok(None);
                };
                let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
                let path = up.download(&rel, &dir)?;
                Ok(Some((rel.tag, path)))
            };
            let _ = tx.send(run().map_err(|e| e.to_string()));
        });
        self.update_rx = Some(rx);
    }

    /// Devolve true quando a versão nova foi instalada e o launcher deve reiniciar.
    fn poll_update(&mut self) -> bool {
        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.update_rx = None;
                    match result {
                        Ok(None) => {
                            self.admin.update =
                                format!("em dia · versão {}", env!("CARGO_PKG_VERSION"));
                        }
                        Ok(Some((tag, path))) => {
                            log::info(format!("atualização {tag} baixada"));
                            self.admin.update = format!("{tag} baixada; instala sem jogo aberto");
                            self.update_ready = Some((tag, path));
                        }
                        Err(e) => {
                            log::error(format!("atualização: {e}"));
                            self.admin.update = format!("falhou: {e}");
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.update_rx = None,
            }
        }
        // Só troca com o launcher na frente e sem jogo aberto.
        if self.playing.is_some() || self.nav.screen != Screen::Library {
            return false;
        }
        let Some((tag, path)) = self.update_ready.take() else {
            return false;
        };
        let Some(exe) = installed_exe() else {
            return false;
        };
        match rl_update::apply(&exe, &path) {
            Ok(()) => {
                log::info(format!("atualizado para {tag}"));
                std::process::Command::new(&exe).spawn().is_ok()
            }
            Err(e) => {
                log::error(format!("instalar atualização: {e}"));
                self.status = format!("Não deu para instalar a atualização: {e}");
                false
            }
        }
    }

    /// Com o menu rápido ou a aba Aparelho aberta, acompanha volume e brilho
    /// mudados pelos botões do Ally. Devolve true quando algo mudou.
    fn poll_levels(&mut self) -> bool {
        let device_tab = self.nav.screen == Screen::Admin && self.admin.tab == admin::Tab::Device;
        if self.nav.screen != Screen::QuickMenu && !device_tab {
            return false;
        }
        let before = (self.device.volume, self.device.brightness);
        self.device.volume = rl_system::device::volume();
        // Brilho pelo WMI é mais lento: no máximo uma vez por segundo.
        if self.levels_tick.elapsed() >= Duration::from_secs(1) {
            self.device.brightness = rl_system::device::brightness();
            self.levels_tick = std::time::Instant::now();
        }
        if (self.device.volume, self.device.brightness) == before {
            return false;
        }
        self.refresh_device(false);
        true
    }

    /// Lê bateria e, se pedido, o resto (volume, brilho, tela, disco).
    fn refresh_device(&mut self, full: bool) {
        use rl_system::device;
        self.device.battery = device::battery().label();
        if full {
            self.device.volume = device::volume();
            self.device.brightness = device::brightness();
            self.device.display = device::display()
                .map(|d| format!("{}×{} · {} Hz", d.width, d.height, d.hz))
                .unwrap_or_else(|| "desconhecida".into());
            self.device.disk = device::free_disk_gb("C:\\")
                .map(|g| format!("{g} GB livres"))
                .unwrap_or_else(|| "desconhecido".into());
        }
        let pct =
            |v: Option<u8>, none: &str| v.map(|v| format!("{v}%")).unwrap_or_else(|| none.into());
        self.admin.device = vec![
            ("Bateria".into(), self.device.battery.clone()),
            ("Tela".into(), self.device.display.clone()),
            ("Armazenamento (C:)".into(), self.device.disk.clone()),
            ("Volume".into(), pct(self.device.volume, "sem saída de som")),
            (
                "Brilho".into(),
                pct(self.device.brightness, "não ajustável nesta tela"),
            ),
        ];
    }

    fn open_armoury(&mut self) {
        match rl_system::open_armoury_crate() {
            Ok(()) => {
                self.armoury = Some(ArmouryWatch {
                    seen: false,
                    since: std::time::Instant::now(),
                })
            }
            Err(e) => self.status = format!("Não deu para abrir o Armoury Crate: {e}"),
        }
    }

    /// Devolve true quando o Armoury Crate fechou e o launcher deve voltar à frente.
    fn poll_armoury(&mut self) -> bool {
        let Some(w) = &mut self.armoury else {
            return false;
        };
        let front = rl_system::window::foreground_exe();
        match front.as_deref() {
            Some(exe) if is_armoury(exe) => {
                w.seen = true;
                false
            }
            _ if rl_system::window::launcher_is_foreground() && w.seen => {
                self.armoury = None;
                false
            }
            _ if w.seen => {
                self.armoury = None;
                true
            }
            _ => {
                if w.since.elapsed() > Duration::from_secs(60) {
                    self.armoury = None;
                }
                false
            }
        }
    }

    /// Executa o que a tela de Configurações pediu.
    fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::None | Effect::EditText => {}
            Effect::OpenArmoury => self.open_armoury(),
            Effect::CheckUpdate => self.check_update(true),
            Effect::ToggleStartup => {
                let on = !self.admin.startup;
                let result = std::env::current_exe()
                    .map_err(anyhow::Error::from)
                    .and_then(|exe| install::set_startup(on, &exe));
                match result {
                    Ok(()) => {
                        self.admin.startup = on;
                        self.admin.message = if on {
                            "O launcher abre sozinho ao entrar no Windows."
                        } else {
                            "O launcher não abre mais sozinho."
                        }
                        .into();
                    }
                    Err(e) => self.admin.message = format!("Não deu para mudar: {e}"),
                }
            }
            Effect::PreviewTheme(t) => self.preview = Some(t),
            Effect::RevertTheme => self.preview = None,
            Effect::SaveTheme(t) => {
                self.preview = None;
                self.settings.theme = t.clone();
                self.admin.theme = t;
                match self.settings.save(&self.paths.settings) {
                    Ok(()) => self.admin.message = "Aparência salva.".into(),
                    Err(e) => self.admin.message = format!("Não deu para salvar: {e}"),
                }
            }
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
            Effect::SaveKey(key) => {
                match rl_system::secrets::write(rl_system::secrets::TARGET, &key) {
                    Ok(()) => {
                        self.start_worker();
                        if let Some(w) = &self.worker {
                            w.send(covers::Job::Missing);
                        }
                        self.admin.message = "Chave salva. Buscando capas…".into();
                    }
                    Err(e) => self.admin.message = e.to_string(),
                }
            }
            Effect::FetchCovers => {
                if let Some(w) = &self.worker {
                    w.send(covers::Job::Missing);
                    self.admin.message = "Buscando capas em segundo plano…".into();
                }
            }
            Effect::ClearCovers => {
                let Some(c) = &self.catalog else { return };
                match c.clear_auto_covers() {
                    Ok(paths) => {
                        for p in &paths {
                            let _ = std::fs::remove_file(p);
                        }
                        self.images.borrow_mut().clear();
                        self.admin.message = format!("{} capas apagadas.", paths.len());
                        self.reload();
                    }
                    Err(e) => self.admin.message = e.to_string(),
                }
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
                // Durante o jogo, nenhuma capa fica na memória.
                self.images.borrow_mut().clear();
                self.playing = Some(Playing {
                    key: Some(g.key.clone()),
                    title: g.title.clone(),
                    session,
                    started_unix: unix_now(),
                });
                self.nav.screen = Screen::Library;
            }
            Err(e) => {
                log::error(format!("abrir {}: {e}", g.title));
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
        let want = self.preview.as_ref().unwrap_or(&self.settings.theme);
        if self.applied.borrow().as_ref() != Some(want) {
            apply_theme(ui, want);
            *self.applied.borrow_mut() = Some(want.clone());
        }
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
            let cover = self.cover_image(&g.key);
            GameItem {
                title: g.title.as_str().into(),
                system: library::system_name(&g.system, &self.emus).into(),
                tint: library::tint(&g.title),
                favorite: g.favorite,
                has_cover: cover.is_some(),
                cover: cover.unwrap_or_default(),
            }
        };
        let window = &row[start.min(end)..end];
        let visible: Vec<GameItem> = window.iter().map(|&i| item(i)).collect();
        // Solta da memória as capas que saíram da tela.
        let keep: HashSet<&GameKey> = window.iter().map(|&i| &self.games[i].key).collect();
        self.images.borrow_mut().retain(|k, _| keep.contains(k));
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
        ui.set_menu_volume(self.device.volume.map(i32::from).unwrap_or(-1));
        ui.set_menu_brightness(self.device.brightness.map(i32::from).unwrap_or(-1));
        ui.set_battery_text(self.device.battery.as_str().into());
        ui.set_menu_confirm(
            match self.nav.confirm {
                Some(menu::SUSPEND) => "Suspender o Ally?",
                Some(menu::SHUTDOWN) => "Desligar o Ally?",
                _ => "",
            }
            .into(),
        );
        let status = if !self.status.is_empty() {
            self.status.as_str()
        } else if self.scan.is_some() {
            "Procurando jogos…"
        } else {
            self.cover_status.as_str()
        };
        match &self.picker {
            None => ui.set_picker_open(false),
            Some(p) => {
                ui.set_picker_open(true);
                ui.set_picker_loading(p.loading);
                let imgs: Vec<slint::Image> = p.options.iter().map(|(_, i)| i.clone()).collect();
                ui.set_picker_options(ModelRc::new(VecModel::from(imgs)));
                ui.set_picker_focus(p.focus as i32);
                let note = if p.loading {
                    "Buscando no SteamGridDB…"
                } else if self.worker.is_none() {
                    "Sem chave do SteamGridDB: escolha um arquivo de imagem."
                } else if p.options.is_empty() {
                    "Nada encontrado. Escolha um arquivo de imagem."
                } else {
                    "A capa escolhida não é trocada pela busca automática."
                };
                ui.set_picker_note(note.into());
            }
        }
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
        ui.set_admin_tab(a.tab.index() as i32);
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
                ui.set_edit_secret(f.focused().id == "chave");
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
        "x" => Input::Alt,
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
    if let Some(dir) = p.db.parent() {
        log::init(&dir.join("logs"));
    }
    log::info(format!("início, versão {}", env!("CARGO_PKG_VERSION")));
    if setup_commands(&args) {
        return Ok(());
    }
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
        settings: settings.clone(),
        preview: None,
        applied: RefCell::new(None),
        all_games: games.clone(),
        games,
        rows: Vec::new(),
        nav: Nav::new(Vec::new()),
        admin: Admin::default(),
        status: String::new(),
        error: String::new(),
        playing: None,
        scan: None,
        cover_paths: HashMap::new(),
        images: RefCell::new(HashMap::new()),
        worker: None,
        cover_status: String::new(),
        picker: None,
        device: DeviceState::default(),
        armoury: None,
        levels_tick: std::time::Instant::now(),
        update_rx: None,
        update_ready: None,
    };
    app.start_worker();
    app.refresh_device(false);
    if let Some(exe) = installed_exe() {
        rl_update::cleanup(&exe);
    }
    app.check_update(false);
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
                if let Some(ui) = weak.upgrade() {
                    let mut a = app.borrow_mut();
                    a.open_armoury();
                    a.push(&ui);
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
        let mut battery_tick = std::time::Instant::now();
        poll_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(500),
            move || {
                let Some(ui) = weak.upgrade() else { return };
                let mut a = app.borrow_mut();
                let scanned = a.poll_scan() | a.poll_covers();
                let ended = a.poll_session();
                let armoury_closed = a.poll_armoury();
                if a.poll_levels() {
                    a.push(&ui);
                }
                if a.poll_update() {
                    drop(a);
                    let _ = slint::quit_event_loop();
                    return;
                }
                // Bateria a cada 30 s, só com o launcher na frente.
                if a.playing.is_none() && battery_tick.elapsed() > Duration::from_secs(30) {
                    a.refresh_device(false);
                    battery_tick = std::time::Instant::now();
                    a.push(&ui);
                }
                if scanned || ended {
                    a.push(&ui);
                }
                drop(a);
                if ended || armoury_closed {
                    rl_system::window::bring_to_front(gamepad::WINDOW_TITLE);
                }
            },
        );
    }

    let _pad = gamepad::start(ui.as_weak(), settings.hotkey.clone(), handle);
    ui.run()?;
    Ok(())
}
