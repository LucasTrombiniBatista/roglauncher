//! Configurações: cadastro de jogos e de emuladores, navegável pelo controle.
//! Sem interface: devolve efeitos para o app executar.

use std::path::PathBuf;

use rl_core::nav::Input;
use rl_core::theme::{Layout, TextSize, ThemeSettings, ACCENTS, BACKGROUNDS, FONTS, PRESETS};
use rl_core::{args, EmulatorConfig, Game, GameKey, Launch, Origin, SystemConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Games,
    Emulators,
    Appearance,
    Covers,
    Device,
}

impl Tab {
    const ORDER: [Tab; 5] = [
        Tab::Games,
        Tab::Emulators,
        Tab::Appearance,
        Tab::Covers,
        Tab::Device,
    ];
    pub fn index(self) -> usize {
        Self::ORDER.iter().position(|t| *t == self).unwrap_or(0)
    }
    fn step(self, by: isize) -> Tab {
        let n = Self::ORDER.len() as isize;
        Self::ORDER[(self.index() as isize + by).rem_euclid(n) as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Manual,
    Hidden,
}

impl Filter {
    pub const ALL: [Filter; 3] = [Filter::All, Filter::Manual, Filter::Hidden];
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "Todos",
            Filter::Manual => "Manuais",
            Filter::Hidden => "Ocultos",
        }
    }
    fn keep(self, g: &Game) -> bool {
        match self {
            Filter::All => true,
            Filter::Manual => g.origin == Origin::Manual,
            Filter::Hidden => g.hidden,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    /// Valores internos e rótulos mostrados.
    Choice(Vec<(String, String)>),
    File {
        folder: bool,
    },
    Button,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub id: &'static str,
    pub label: &'static str,
    pub value: String,
    pub kind: FieldKind,
}

impl Field {
    fn new(
        id: &'static str,
        label: &'static str,
        value: impl Into<String>,
        kind: FieldKind,
    ) -> Self {
        Self {
            id,
            label,
            value: value.into(),
            kind,
        }
    }

    /// Texto mostrado na tela.
    pub fn display(&self) -> String {
        // A chave nunca aparece inteira na tela.
        if self.id == "chave" && !self.value.is_empty() {
            let head: String = self.value.chars().take(4).collect();
            return format!("{head}… ({} caracteres)", self.value.chars().count());
        }
        match &self.kind {
            FieldKind::Choice(opts) => opts
                .iter()
                .find(|(v, _)| *v == self.value)
                .map(|(_, l)| format!("◀ {l} ▶"))
                .unwrap_or_default(),
            _ => self.value.clone(),
        }
    }

    fn cycle(&mut self, step: isize) {
        if let FieldKind::Choice(opts) = &self.kind {
            let i = opts.iter().position(|(v, _)| *v == self.value).unwrap_or(0) as isize;
            let n = opts.len() as isize;
            self.value = opts[((i + step).rem_euclid(n)) as usize].0.clone();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormKind {
    Game { replaces: Option<GameKey> },
    Emulator { replaces: Option<String> },
    ApiKey,
    Appearance,
}

#[derive(Debug, Clone)]
pub struct Form {
    pub kind: FormKind,
    pub fields: Vec<Field>,
    pub focus: usize,
    pub editing: bool,
}

impl Form {
    pub fn title(&self) -> &'static str {
        match &self.kind {
            FormKind::Game { replaces: None } => "Adicionar jogo",
            FormKind::Game { .. } => "Editar jogo",
            FormKind::Emulator { replaces: None } => "Adicionar sistema",
            FormKind::Emulator { .. } => "Editar sistema",
            FormKind::ApiKey => "Chave do SteamGridDB",
            FormKind::Appearance => "Personalização",
        }
    }

    pub fn get(&self, id: &str) -> &str {
        self.fields
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.value.as_str())
            .unwrap_or("")
    }

    fn set(&mut self, id: &str, v: String) {
        if let Some(f) = self.fields.iter_mut().find(|f| f.id == id) {
            f.value = v;
        }
    }

    pub fn focused(&self) -> &Field {
        &self.fields[self.focus]
    }
}

/// O que o app precisa fazer depois de uma entrada.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    None,
    Close,
    /// Abrir o seletor de arquivo ou pasta para o campo em foco.
    Pick {
        folder: bool,
    },
    /// Mostrar a caixa de texto para o campo em foco.
    EditText,
    SaveGame {
        game: Game,
        replaces: Option<GameKey>,
    },
    DeleteGame(GameKey),
    ToggleHidden(GameKey),
    SaveEmulator {
        id: String,
        cfg: SystemConfig,
        replaces: Option<String>,
    },
    DeleteEmulator(String),
    TestEmulator(SystemConfig),
    SaveKey(String),
    FetchCovers,
    ClearCovers,
    OpenArmoury,
    ToggleStartup,
    CheckUpdate,
    /// Aplica na hora, sem salvar.
    PreviewTheme(ThemeSettings),
    SaveTheme(ThemeSettings),
    RevertTheme,
}

/// Estado das capas, informado pelo app antes de desenhar.
#[derive(Debug, Default, Clone, Copy)]
pub struct CoverInfo {
    pub has_key: bool,
    pub missing: usize,
}

#[derive(Debug)]
pub struct Admin {
    pub tab: Tab,
    pub filter: Filter,
    pub focus: usize,
    pub form: Option<Form>,
    pub message: String,
    pub covers: CoverInfo,
    /// Leituras do aparelho (rótulo, valor), informadas pelo app.
    pub device: Vec<(String, String)>,
    /// Aparência salva, informada pelo app.
    pub theme: ThemeSettings,
    /// Abre sozinho ao entrar no Windows, informado pelo app.
    pub startup: bool,
    /// Estado da atualização, informado pelo app.
    pub update: String,
}

pub struct ListRow {
    pub title: String,
    pub detail: String,
    pub warn: bool,
}

impl Default for Admin {
    fn default() -> Self {
        Self {
            tab: Tab::Games,
            filter: Filter::All,
            focus: 0,
            form: None,
            message: String::new(),
            covers: CoverInfo::default(),
            device: Vec::new(),
            theme: ThemeSettings::default(),
            startup: false,
            update: String::new(),
        }
    }
}

impl Admin {
    pub fn visible_games(&self, games: &[Game]) -> Vec<usize> {
        (0..games.len())
            .filter(|&i| self.filter.keep(&games[i]))
            .collect()
    }

    /// Linha 0 é sempre "Adicionar".
    pub fn rows(&self, games: &[Game], emus: &EmulatorConfig) -> Vec<ListRow> {
        let mut out = Vec::new();
        match self.tab {
            Tab::Games => {
                out.push(ListRow {
                    title: "+ Adicionar jogo".into(),
                    detail: String::new(),
                    warn: false,
                });
                for i in self.visible_games(games) {
                    let g = &games[i];
                    let origin = if g.origin == Origin::Manual {
                        "manual"
                    } else {
                        "automático"
                    };
                    let mut detail = format!(
                        "{} · {origin}",
                        crate::library::system_name(&g.system, emus)
                    );
                    if g.hidden {
                        detail.push_str(" · oculto");
                    }
                    if !g.available {
                        detail.push_str(" · não encontrado");
                    }
                    out.push(ListRow {
                        title: g.title.clone(),
                        detail,
                        warn: !g.available,
                    });
                }
            }
            Tab::Appearance => {
                let t = &self.theme;
                out.push(ListRow {
                    title: "Personalizar aparência".into(),
                    detail: format!(
                        "{} · {} · {}",
                        t.preset_name().unwrap_or("Personalizado"),
                        t.font,
                        if t.layout == Layout::Shelf {
                            "Estante"
                        } else {
                            "Fileira"
                        }
                    ),
                    warn: false,
                });
            }
            Tab::Device => {
                out.push(ListRow {
                    title: "Abrir Armoury Crate".into(),
                    detail: "desempenho, ventoinha, TDP, RGB e botões".into(),
                    warn: false,
                });
                out.push(ListRow {
                    title: "Abrir ao entrar no Windows".into(),
                    detail: if self.startup { "sim" } else { "não" }.into(),
                    warn: false,
                });
                out.push(ListRow {
                    title: "Procurar atualização".into(),
                    detail: self.update.clone(),
                    warn: false,
                });
                for (label, value) in self.device.iter().chain(&[(
                    "Sobre".to_string(),
                    format!(
                        "RogLauncher {} · MIT · interface feita com Slint",
                        env!("CARGO_PKG_VERSION")
                    ),
                )]) {
                    out.push(ListRow {
                        title: label.clone(),
                        detail: value.clone(),
                        warn: false,
                    });
                }
            }
            Tab::Covers => {
                let key = if self.covers.has_key {
                    "definida"
                } else {
                    "não definida: Ⓐ para colar"
                };
                out.push(ListRow {
                    title: "Chave do SteamGridDB".into(),
                    detail: key.into(),
                    warn: !self.covers.has_key,
                });
                out.push(ListRow {
                    title: "Buscar capas que faltam".into(),
                    detail: format!("{} sem capa", self.covers.missing),
                    warn: false,
                });
                out.push(ListRow {
                    title: "Apagar capas baixadas".into(),
                    detail: "as escolhidas à mão ficam".into(),
                    warn: false,
                });
            }
            Tab::Emulators => {
                out.push(ListRow {
                    title: "+ Adicionar sistema".into(),
                    detail: String::new(),
                    warn: false,
                });
                for (id, s) in &emus.systems {
                    let ok = s.executable.is_file();
                    let detail = if ok {
                        let exe = s
                            .executable
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        format!("{id} · {exe}")
                    } else {
                        format!("{id} · emulador ausente")
                    };
                    out.push(ListRow {
                        title: s.name.clone(),
                        detail,
                        warn: !ok,
                    });
                }
            }
        }
        out
    }

    pub fn input(&mut self, i: Input, games: &[Game], emus: &EmulatorConfig) -> Effect {
        self.message.clear();
        if self.form.is_some() {
            return self.form_input(i, emus);
        }
        let len = self.rows(games, emus).len();
        match i {
            Input::Back => return Effect::Close,
            Input::Up => self.focus = self.focus.saturating_sub(1),
            Input::Down => self.focus = (self.focus + 1).min(len - 1),
            Input::PageLeft | Input::PageRight => {
                self.tab = self.tab.step(if i == Input::PageRight { 1 } else { -1 });
                self.focus = 0;
            }
            Input::Left | Input::Right if self.tab == Tab::Games => {
                let k = Filter::ALL
                    .iter()
                    .position(|f| *f == self.filter)
                    .unwrap_or(0);
                let step = if i == Input::Right {
                    1
                } else {
                    Filter::ALL.len() - 1
                };
                self.filter = Filter::ALL[(k + step) % Filter::ALL.len()];
                self.focus = 0;
            }
            Input::Favorite if self.tab == Tab::Games && self.focus > 0 => {
                let idx = self.visible_games(games)[self.focus - 1];
                return Effect::ToggleHidden(games[idx].key.clone());
            }
            Input::Accept if self.tab == Tab::Covers => {
                return match self.focus {
                    0 => {
                        self.form = Some(Form {
                            kind: FormKind::ApiKey,
                            fields: vec![
                                Field::new(
                                    "chave",
                                    "Chave da API (steamgriddb.com, Preferências, API)",
                                    "",
                                    FieldKind::Text,
                                ),
                                Field::new(
                                    "salvar",
                                    "Salvar no Gerenciador de Credenciais",
                                    "",
                                    FieldKind::Button,
                                ),
                            ],
                            focus: 0,
                            editing: false,
                        });
                        Effect::None
                    }
                    1 if !self.covers.has_key => {
                        self.message = "Defina a chave do SteamGridDB primeiro.".into();
                        Effect::None
                    }
                    1 => Effect::FetchCovers,
                    _ => Effect::ClearCovers,
                };
            }
            Input::Accept if self.tab == Tab::Appearance => {
                self.form = Some(appearance_form(&self.theme));
                return Effect::None;
            }
            Input::Accept if self.tab == Tab::Device => {
                return match self.focus {
                    0 => Effect::OpenArmoury,
                    1 => Effect::ToggleStartup,
                    2 => Effect::CheckUpdate,
                    _ => Effect::None,
                };
            }
            Input::Accept => self.open_selected(games, emus),
            _ => {}
        }
        Effect::None
    }

    fn open_selected(&mut self, games: &[Game], emus: &EmulatorConfig) {
        match (self.tab, self.focus) {
            (Tab::Games, 0) => self.form = Some(game_form(None, emus)),
            (Tab::Games, n) => {
                let g = &games[self.visible_games(games)[n - 1]];
                if g.origin == Origin::Manual {
                    self.form = Some(game_form(Some(g), emus));
                } else {
                    self.message = "Jogo encontrado sozinho: Ⓨ oculta ou mostra.".into();
                }
            }
            (Tab::Emulators, 0) => self.form = Some(emulator_form(None)),
            (Tab::Covers | Tab::Device | Tab::Appearance, _) => {}
            (Tab::Emulators, n) => {
                if let Some((id, s)) = emus.systems.iter().nth(n - 1) {
                    self.form = Some(emulator_form(Some((id, s))));
                }
            }
        }
    }

    fn form_input(&mut self, i: Input, emus: &EmulatorConfig) -> Effect {
        let form = self.form.as_mut().expect("form");
        let appearance = form.kind == FormKind::Appearance;
        match i {
            Input::Back => {
                self.form = None;
                // Sair sem salvar desfaz a prévia.
                return if appearance {
                    Effect::RevertTheme
                } else {
                    Effect::None
                };
            }
            Input::Up => form.focus = form.focus.saturating_sub(1),
            Input::Down => form.focus = (form.focus + 1).min(form.fields.len() - 1),
            Input::Left | Input::Right => {
                let step = if i == Input::Right { 1 } else { -1 };
                form.fields[form.focus].cycle(step);
                if appearance {
                    return Effect::PreviewTheme(sync_appearance(form));
                }
            }
            Input::Accept => {
                let f = form.focused().clone();
                return match (&f.kind, f.id) {
                    (FieldKind::Text, _) => {
                        form.editing = true;
                        Effect::EditText
                    }
                    // Link não tem arquivo: vira texto.
                    (FieldKind::File { .. }, "alvo") if form.get("tipo") == "link" => {
                        form.editing = true;
                        Effect::EditText
                    }
                    (FieldKind::File { folder }, _) => Effect::Pick { folder: *folder },
                    (FieldKind::Choice(_), _) => {
                        form.fields[form.focus].cycle(1);
                        if appearance {
                            Effect::PreviewTheme(sync_appearance(form))
                        } else {
                            Effect::None
                        }
                    }
                    (FieldKind::Button, id) => self.button(id, emus),
                };
            }
            _ => {}
        }
        Effect::None
    }

    fn button(&mut self, id: &str, emus: &EmulatorConfig) -> Effect {
        let form = self.form.as_ref().expect("form");
        let result = match (&form.kind, id) {
            (FormKind::Game { replaces }, "salvar") => {
                build_game(form, emus).map(|game| Effect::SaveGame {
                    game,
                    replaces: replaces.clone(),
                })
            }
            (FormKind::Game { replaces: Some(k) }, "excluir") => Ok(Effect::DeleteGame(k.clone())),
            (FormKind::Emulator { replaces }, "salvar") => {
                build_emulator(form).map(|(id, cfg)| Effect::SaveEmulator {
                    id,
                    cfg,
                    replaces: replaces.clone(),
                })
            }
            (FormKind::Emulator { .. }, "testar") => {
                build_emulator(form).map(|(_, cfg)| Effect::TestEmulator(cfg))
            }
            (FormKind::Emulator { replaces: Some(id) }, "excluir") => {
                Ok(Effect::DeleteEmulator(id.clone()))
            }
            (FormKind::Appearance, "salvar") => Ok(Effect::SaveTheme(theme_from_form(form))),
            (FormKind::ApiKey, "salvar") => match form.get("chave").trim() {
                k if k.len() < 16 || !k.chars().all(|c| c.is_ascii_alphanumeric()) => {
                    Err("Essa não parece uma chave do SteamGridDB (32 letras e números).".into())
                }
                k => Ok(Effect::SaveKey(k.to_string())),
            },
            _ => Ok(Effect::None),
        };
        match result {
            Ok(e) => {
                if !matches!(e, Effect::TestEmulator(_) | Effect::None) {
                    self.form = None;
                }
                e
            }
            Err(msg) => {
                self.message = msg;
                Effect::None
            }
        }
    }

    /// Texto confirmado na caixa de edição.
    pub fn commit_text(&mut self, text: &str) {
        if let Some(f) = &mut self.form {
            let id = f.focused().id;
            f.set(id, text.trim().to_string());
            f.editing = false;
        }
    }

    pub fn cancel_text(&mut self) {
        if let Some(f) = &mut self.form {
            f.editing = false;
        }
    }

    /// Caminho escolhido no seletor. Para jogos, sugere o título pelo nome do arquivo.
    pub fn picked(&mut self, path: PathBuf) {
        let Some(f) = &mut self.form else { return };
        let id = f.focused().id;
        f.set(id, path.to_string_lossy().into_owned());
        if id == "alvo" && f.get("titulo").is_empty() {
            f.set("titulo", rl_sources::roms::title_from(&path));
        }
    }

    pub fn is_editing(&self) -> bool {
        self.form.as_ref().is_some_and(|f| f.editing)
    }
}

fn opts(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(v, l)| (v.to_string(), l.to_string()))
        .collect()
}

/// Inclui o valor atual na lista, caso tenha vindo editado à mão no arquivo.
fn with_current(list: &[&str], current: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = list
        .iter()
        .map(|c| (c.to_string(), c.to_string()))
        .collect();
    if !v.iter().any(|(c, _)| c.eq_ignore_ascii_case(current)) {
        v.insert(0, (current.to_string(), current.to_string()));
    }
    v
}

fn appearance_form(t: &ThemeSettings) -> Form {
    let mut presets: Vec<(String, String)> = PRESETS
        .iter()
        .map(|(n, _, _)| (n.to_string(), n.to_string()))
        .collect();
    presets.push(("custom".into(), "Personalizado".into()));
    let size = match t.text_size {
        TextSize::Small => "small",
        TextSize::Medium => "medium",
        TextSize::Large => "large",
    };
    let fields = vec![
        Field::new(
            "tema",
            "Tema",
            t.preset_name().unwrap_or("custom"),
            FieldKind::Choice(presets),
        ),
        Field::new(
            "cor",
            "Cor principal",
            t.accent.to_uppercase(),
            FieldKind::Choice(with_current(&ACCENTS, &t.accent.to_uppercase())),
        ),
        Field::new(
            "fundo",
            "Cor de fundo",
            t.background.to_uppercase(),
            FieldKind::Choice(with_current(&BACKGROUNDS, &t.background.to_uppercase())),
        ),
        Field::new(
            "fonte",
            "Fonte",
            t.font.clone(),
            FieldKind::Choice(with_current(&FONTS, &t.font)),
        ),
        Field::new(
            "tamanho",
            "Tamanho do texto",
            size,
            FieldKind::Choice(opts(&[
                ("small", "pequeno"),
                ("medium", "médio"),
                ("large", "grande"),
            ])),
        ),
        Field::new(
            "layout",
            "Layout da biblioteca",
            if t.layout == Layout::Shelf {
                "shelf"
            } else {
                "row"
            },
            FieldKind::Choice(opts(&[("shelf", "Estante"), ("row", "Fileira")])),
        ),
        Field::new(
            "animacoes",
            "Animações",
            if t.animations { "on" } else { "off" },
            FieldKind::Choice(opts(&[("on", "completas"), ("off", "reduzidas")])),
        ),
        Field::new("salvar", "Salvar", "", FieldKind::Button),
    ];
    Form {
        kind: FormKind::Appearance,
        fields,
        focus: 0,
        editing: false,
    }
}

/// Mantém tema e cores coerentes depois de uma troca, e devolve a aparência resultante.
fn sync_appearance(form: &mut Form) -> ThemeSettings {
    match form.focused().id {
        "tema" => {
            if let Some((_, a, b)) = PRESETS.iter().find(|(n, _, _)| *n == form.get("tema")) {
                form.set("cor", a.to_string());
                form.set("fundo", b.to_string());
            }
        }
        "cor" | "fundo" => {
            let t = theme_from_form(form);
            form.set("tema", t.preset_name().unwrap_or("custom").to_string());
        }
        _ => {}
    }
    theme_from_form(form)
}

fn theme_from_form(f: &Form) -> ThemeSettings {
    ThemeSettings {
        accent: f.get("cor").to_string(),
        background: f.get("fundo").to_string(),
        font: f.get("fonte").to_string(),
        text_size: match f.get("tamanho") {
            "small" => TextSize::Small,
            "large" => TextSize::Large,
            _ => TextSize::Medium,
        },
        layout: if f.get("layout") == "row" {
            Layout::Row
        } else {
            Layout::Shelf
        },
        animations: f.get("animacoes") != "off",
    }
}

fn system_choices(emus: &EmulatorConfig) -> Vec<(String, String)> {
    let mut v = vec![("pc".to_string(), "PC".to_string())];
    v.extend(
        emus.systems
            .iter()
            .map(|(id, s)| (id.clone(), s.name.clone())),
    );
    v
}

fn game_form(g: Option<&Game>, emus: &EmulatorConfig) -> Form {
    let (tipo, alvo, argline) = match g.map(|g| &g.launch) {
        Some(Launch::Rom { path }) => ("rom", path.to_string_lossy().into_owned(), String::new()),
        Some(Launch::Link { url }) => ("link", url.clone(), String::new()),
        Some(Launch::Exe { path, args: a }) => {
            ("exe", path.to_string_lossy().into_owned(), args::join(a))
        }
        _ => ("exe", String::new(), String::new()),
    };
    let tipos = vec![
        ("exe".to_string(), "Executável".to_string()),
        ("rom".to_string(), "ROM com emulador".to_string()),
        ("link".to_string(), "Link (Epic, Xbox, site)".to_string()),
    ];
    let mut fields = vec![
        Field::new(
            "titulo",
            "Título",
            g.map(|g| g.title.clone()).unwrap_or_default(),
            FieldKind::Text,
        ),
        Field::new("tipo", "Tipo", tipo, FieldKind::Choice(tipos)),
        Field::new(
            "alvo",
            "Arquivo ou link",
            alvo,
            FieldKind::File { folder: false },
        ),
        Field::new(
            "colecao",
            "Coleção",
            g.map(|g| g.system.clone()).unwrap_or_else(|| "pc".into()),
            FieldKind::Choice(system_choices(emus)),
        ),
        Field::new("args", "Argumentos (opcional)", argline, FieldKind::Text),
        Field::new("salvar", "Salvar", "", FieldKind::Button),
    ];
    if g.is_some() {
        fields.push(Field::new("excluir", "Excluir jogo", "", FieldKind::Button));
    }
    Form {
        kind: FormKind::Game {
            replaces: g.map(|g| g.key.clone()),
        },
        fields,
        focus: 0,
        editing: false,
    }
}

fn emulator_form(e: Option<(&String, &SystemConfig)>) -> Form {
    let s = e.map(|(_, s)| s);
    let mut fields = vec![
        Field::new(
            "id",
            "Sistema (pasta, ex.: snes)",
            e.map(|(id, _)| id.clone()).unwrap_or_default(),
            FieldKind::Text,
        ),
        Field::new(
            "nome",
            "Nome na tela",
            s.map(|s| s.name.clone()).unwrap_or_default(),
            FieldKind::Text,
        ),
        Field::new(
            "exe",
            "Executável do emulador",
            s.map(|s| s.executable.to_string_lossy().into_owned())
                .unwrap_or_default(),
            FieldKind::File { folder: false },
        ),
        Field::new(
            "args",
            "Argumentos, com {rom}",
            s.map(|s| args::join(&s.args))
                .unwrap_or_else(|| "{rom}".into()),
            FieldKind::Text,
        ),
        Field::new(
            "roms",
            "Pasta de ROMs",
            s.map(|s| s.roms.to_string_lossy().into_owned())
                .unwrap_or_default(),
            FieldKind::File { folder: true },
        ),
        Field::new(
            "ext",
            "Extensões",
            s.map(|s| s.extensions.join(" ")).unwrap_or_default(),
            FieldKind::Text,
        ),
        Field::new("testar", "Testar com um jogo", "", FieldKind::Button),
        Field::new("salvar", "Salvar", "", FieldKind::Button),
    ];
    if e.is_some() {
        fields.push(Field::new(
            "excluir",
            "Excluir sistema",
            "",
            FieldKind::Button,
        ));
    }
    Form {
        kind: FormKind::Emulator {
            replaces: e.map(|(id, _)| id.clone()),
        },
        fields,
        focus: 0,
        editing: false,
    }
}

fn build_game(f: &Form, emus: &EmulatorConfig) -> Result<Game, String> {
    let title = f.get("titulo").trim();
    if title.is_empty() {
        return Err("Falta o título.".into());
    }
    let alvo = f.get("alvo").trim();
    if alvo.is_empty() {
        return Err("Falta o arquivo ou link.".into());
    }
    let system = f.get("colecao").to_string();
    let launch = match f.get("tipo") {
        "link" => {
            if !rl_system::is_allowed_uri(alvo) {
                return Err("Link não aceito. Use steam://, com.epicgames.launcher://, xbox:// ou https://.".into());
            }
            Launch::Link {
                url: alvo.to_string(),
            }
        }
        "rom" => {
            if !emus.systems.contains_key(&system) {
                return Err("Escolha a coleção de um emulador cadastrado.".into());
            }
            if !PathBuf::from(alvo).is_file() {
                return Err("Arquivo não encontrado.".into());
            }
            Launch::Rom { path: alvo.into() }
        }
        _ => {
            if !PathBuf::from(alvo).is_file() {
                return Err("Arquivo não encontrado.".into());
            }
            Launch::Exe {
                path: alvo.into(),
                args: args::split(f.get("args")),
            }
        }
    };
    Ok(Game::new(Origin::Manual, system, title, launch))
}

fn build_emulator(f: &Form) -> Result<(String, SystemConfig), String> {
    let id = f.get("id").trim().to_lowercase();
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Sistema: use só letras, números, - ou _ (ex.: snes).".into());
    }
    let exe = PathBuf::from(f.get("exe").trim());
    if !exe.is_file() {
        return Err("Executável do emulador não encontrado.".into());
    }
    let a = args::split(f.get("args"));
    if !a.iter().any(|x| x.contains("{rom}")) {
        return Err("Os argumentos precisam de {rom} no lugar da ROM.".into());
    }
    let roms = PathBuf::from(f.get("roms").trim());
    if !roms.is_dir() {
        return Err("Pasta de ROMs não encontrada.".into());
    }
    let extensions: Vec<String> = f
        .get("ext")
        .split([' ', ','])
        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
        .filter(|e| !e.is_empty())
        .collect();
    if extensions.is_empty() {
        return Err("Informe ao menos uma extensão (ex.: sfc zip).".into());
    }
    let name = match f.get("nome").trim() {
        "" => id.to_uppercase(),
        n => n.to_string(),
    };
    Ok((
        id,
        SystemConfig {
            name,
            executable: exe,
            args: a,
            roms,
            extensions,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn games() -> Vec<Game> {
        let mut a = Game::new(Origin::Steam, "steam", "Auto", Launch::Steam { app_id: 1 });
        a.hidden = true;
        let m = Game::new(
            Origin::Manual,
            "pc",
            "Manual",
            Launch::Link {
                url: "https://x".into(),
            },
        );
        vec![a, m]
    }

    fn focus_field(a: &mut Admin, id: &str) {
        let f = a.form.as_mut().unwrap();
        f.focus = f.fields.iter().position(|x| x.id == id).unwrap();
    }

    #[test]
    fn filters_and_hide() {
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        assert_eq!(a.rows(&g, &e).len(), 3);
        a.input(Input::Right, &g, &e);
        assert_eq!(a.filter, Filter::Manual);
        assert_eq!(a.rows(&g, &e).len(), 2);
        a.input(Input::Right, &g, &e);
        a.input(Input::Down, &g, &e);
        assert_eq!(
            a.input(Input::Favorite, &g, &e),
            Effect::ToggleHidden(g[0].key.clone())
        );
    }

    #[test]
    fn auto_game_does_not_open_form() {
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        a.input(Input::Down, &g, &e);
        a.input(Input::Accept, &g, &e);
        assert!(a.form.is_none());
        assert!(!a.message.is_empty());
        a.input(Input::Down, &g, &e);
        a.input(Input::Accept, &g, &e);
        assert_eq!(a.form.as_ref().unwrap().title(), "Editar jogo");
    }

    #[test]
    fn add_link_game() {
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        a.input(Input::Accept, &g, &e);
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::EditText);
        a.commit_text("  Fortnite ");
        focus_field(&mut a, "tipo");
        a.input(Input::Left, &g, &e);
        assert_eq!(a.form.as_ref().unwrap().get("tipo"), "link");
        a.input(Input::Right, &g, &e);
        a.input(Input::Right, &g, &e);
        assert_eq!(a.form.as_ref().unwrap().get("tipo"), "rom");
        a.input(Input::Right, &g, &e);
        assert_eq!(a.form.as_ref().unwrap().get("tipo"), "link");
        focus_field(&mut a, "alvo");
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::EditText);
        a.commit_text("file:///C:/x.exe");
        focus_field(&mut a, "salvar");
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::None);
        assert!(a.message.contains("Link"));
        focus_field(&mut a, "alvo");
        a.input(Input::Accept, &g, &e);
        a.commit_text("com.epicgames.launcher://apps/fn?action=launch");
        focus_field(&mut a, "salvar");
        match a.input(Input::Accept, &g, &e) {
            Effect::SaveGame {
                game,
                replaces: None,
            } => {
                assert_eq!(game.title, "Fortnite");
                assert_eq!(game.origin, Origin::Manual);
            }
            other => panic!("{other:?}"),
        }
        assert!(a.form.is_none());
    }

    #[test]
    fn exe_picks_title_from_file() {
        let exe = std::env::current_exe().unwrap();
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        a.input(Input::Accept, &g, &e);
        focus_field(&mut a, "alvo");
        assert_eq!(
            a.input(Input::Accept, &g, &e),
            Effect::Pick { folder: false }
        );
        a.picked(exe.clone());
        assert!(!a.form.as_ref().unwrap().get("titulo").is_empty());
        focus_field(&mut a, "args");
        a.input(Input::Accept, &g, &e);
        a.commit_text(r#"--modo "tela cheia""#);
        focus_field(&mut a, "salvar");
        match a.input(Input::Accept, &g, &e) {
            Effect::SaveGame { game, .. } => {
                assert_eq!(
                    game.launch,
                    Launch::Exe {
                        path: exe,
                        args: vec!["--modo".into(), "tela cheia".into()]
                    }
                )
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn emulator_validation_and_save() {
        let exe = std::env::current_exe().unwrap();
        let dir = std::env::temp_dir();
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        a.input(Input::PageRight, &g, &e);
        assert_eq!(a.tab, Tab::Emulators);
        a.input(Input::Accept, &g, &e);
        focus_field(&mut a, "salvar");
        a.input(Input::Accept, &g, &e);
        assert!(a.message.starts_with("Sistema"));
        let f = a.form.as_mut().unwrap();
        f.set("id", "SNES".into());
        f.set("exe", exe.to_string_lossy().into());
        f.set("roms", dir.to_string_lossy().into());
        f.set("args", "-f".into());
        f.set("ext", ".SFC, zip".into());
        a.input(Input::Accept, &g, &e);
        assert!(a.message.contains("{rom}"));
        a.form
            .as_mut()
            .unwrap()
            .set("args", r#"-L "cores\snes 9x.dll" {rom}"#.into());
        focus_field(&mut a, "testar");
        assert!(matches!(
            a.input(Input::Accept, &g, &e),
            Effect::TestEmulator(_)
        ));
        assert!(a.form.is_some());
        focus_field(&mut a, "salvar");
        match a.input(Input::Accept, &g, &e) {
            Effect::SaveEmulator {
                id,
                cfg,
                replaces: None,
            } => {
                assert_eq!(id, "snes");
                assert_eq!(cfg.name, "SNES");
                assert_eq!(cfg.extensions, vec!["sfc", "zip"]);
                assert_eq!(cfg.args[1], r"cores\snes 9x.dll");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn covers_tab_and_key() {
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        a.input(Input::PageLeft, &g, &e);
        a.input(Input::PageLeft, &g, &e);
        assert_eq!(a.tab, Tab::Covers);
        assert_eq!(a.rows(&g, &e).len(), 3);
        a.input(Input::Down, &g, &e);
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::None);
        assert!(a.message.contains("chave"));
        a.covers.has_key = true;
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::FetchCovers);
        a.input(Input::Up, &g, &e);
        a.input(Input::Accept, &g, &e);
        a.input(Input::Accept, &g, &e);
        a.commit_text("curta");
        focus_field(&mut a, "salvar");
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::None);
        let k = "0123456789abcdef0123456789abcdef";
        focus_field(&mut a, "chave");
        a.input(Input::Accept, &g, &e);
        a.commit_text(k);
        assert!(!a.form.as_ref().unwrap().fields[0].display().contains(k));
        focus_field(&mut a, "salvar");
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::SaveKey(k.into()));
    }

    #[test]
    fn device_tab() {
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin {
            device: vec![("Bateria".into(), "78%".into())],
            ..Admin::default()
        };
        a.input(Input::PageLeft, &g, &e);
        assert_eq!(a.tab, Tab::Device);
        assert_eq!(a.rows(&g, &e).len(), 5);
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::OpenArmoury);
        a.input(Input::Down, &g, &e);
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::ToggleStartup);
        a.input(Input::Down, &g, &e);
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::CheckUpdate);
        a.input(Input::Down, &g, &e);
        assert_eq!(a.input(Input::Accept, &g, &e), Effect::None);
        a.input(Input::PageRight, &g, &e);
        assert_eq!(a.tab, Tab::Games);
    }

    #[test]
    fn appearance_preview_save_and_revert() {
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        a.input(Input::PageRight, &g, &e);
        a.input(Input::PageRight, &g, &e);
        assert_eq!(a.tab, Tab::Appearance);
        a.input(Input::Accept, &g, &e);
        // Tema seguinte: Estante, com as cores dele.
        match a.input(Input::Right, &g, &e) {
            Effect::PreviewTheme(t) => {
                assert_eq!(t.accent, "#E86A33");
                assert_eq!(t.preset_name(), Some("Estante"));
            }
            other => panic!("{other:?}"),
        }
        // Trocar a cor vira tema personalizado.
        focus_field(&mut a, "cor");
        a.input(Input::Right, &g, &e);
        assert_eq!(a.form.as_ref().unwrap().get("tema"), "custom");
        focus_field(&mut a, "layout");
        a.input(Input::Right, &g, &e);
        focus_field(&mut a, "salvar");
        match a.input(Input::Accept, &g, &e) {
            Effect::SaveTheme(t) => assert_eq!(t.layout, Layout::Row),
            other => panic!("{other:?}"),
        }
        a.input(Input::Accept, &g, &e);
        assert_eq!(a.input(Input::Back, &g, &e), Effect::RevertTheme);
    }

    #[test]
    fn back_closes_form_then_screen() {
        let (g, e) = (games(), EmulatorConfig::default());
        let mut a = Admin::default();
        a.input(Input::Accept, &g, &e);
        assert_eq!(a.input(Input::Back, &g, &e), Effect::None);
        assert!(a.form.is_none());
        assert_eq!(a.input(Input::Back, &g, &e), Effect::Close);
    }
}
