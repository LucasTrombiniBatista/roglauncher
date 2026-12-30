//! Lógica de foco da biblioteca, sem interface: fileiras (coleções) e itens.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Left,
    Right,
    Up,
    Down,
    /// Ⓐ
    Accept,
    /// Ⓑ
    Back,
    /// Ⓨ
    Favorite,
    /// Ⓧ: trocar capa no detalhe
    Alt,
    /// LB / RB: pula 5 itens
    PageLeft,
    PageRight,
    /// Start: ajustes rápidos
    Menu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Library,
    Detail,
    QuickMenu,
    Error,
    /// Configurações: a tela tem lógica própria, fora daqui.
    Admin,
}

/// O que a tela pede para o resto do app fazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    None,
    Launch {
        row: usize,
        item: usize,
    },
    ToggleFavorite {
        row: usize,
        item: usize,
    },
    /// Item escolhido no menu rápido.
    MenuItem(usize),
    ChangeCover {
        row: usize,
        item: usize,
    },
    /// ◀ ▶ num ajuste do menu rápido (volume ou brilho).
    MenuAdjust {
        item: usize,
        delta: i32,
    },
}

/// Itens do menu rápido, em ordem.
pub mod menu {
    pub const VOLUME: usize = 0;
    pub const BRIGHTNESS: usize = 1;
    pub const SETTINGS: usize = 2;
    pub const ARMOURY: usize = 3;
    pub const SUSPEND: usize = 4;
    pub const SHUTDOWN: usize = 5;
}
pub const MENU_ITEMS: usize = 6;
/// Passo de volume e brilho, em pontos percentuais.
pub const MENU_STEP: i32 = 5;

#[derive(Debug, Clone)]
pub struct Nav {
    /// Quantidade de itens em cada fileira.
    rows: Vec<usize>,
    row: usize,
    /// Posição lembrada em cada fileira.
    cols: Vec<usize>,
    pub screen: Screen,
    pub menu_focus: usize,
    /// Item do menu esperando confirmação (suspender ou desligar).
    pub confirm: Option<usize>,
}

pub const PAGE: usize = 5;

impl Nav {
    pub fn new(rows: Vec<usize>) -> Self {
        let cols = vec![0; rows.len()];
        let mut n = Self {
            rows,
            row: 0,
            cols,
            screen: Screen::Library,
            menu_focus: 0,
            confirm: None,
        };
        n.row = n.next_non_empty(0, 1).unwrap_or(0);
        n
    }

    /// Troca as fileiras mantendo a posição quando possível.
    pub fn set_rows(&mut self, rows: Vec<usize>) {
        self.cols.resize(rows.len(), 0);
        for (c, len) in self.cols.iter_mut().zip(&rows) {
            *c = (*c).min(len.saturating_sub(1));
        }
        self.rows = rows;
        if self.row >= self.rows.len() || self.rows[self.row] == 0 {
            self.row = self.next_non_empty(0, 1).unwrap_or(0);
        }
    }

    pub fn row(&self) -> usize {
        self.row
    }

    pub fn item(&self) -> usize {
        self.cols.get(self.row).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|&n| n == 0)
    }

    pub fn show_error(&mut self) {
        self.screen = Screen::Error;
    }

    pub fn input(&mut self, i: Input) -> Command {
        match self.screen {
            Screen::Library => self.library(i),
            Screen::Detail => match i {
                Input::Accept => self.launch(),
                Input::Favorite => self.favorite(),
                Input::Alt => Command::ChangeCover {
                    row: self.row,
                    item: self.item(),
                },
                Input::Back => {
                    self.screen = Screen::Library;
                    Command::None
                }
                _ => Command::None,
            },
            Screen::QuickMenu => self.quick_menu(i),
            Screen::Error => {
                if matches!(i, Input::Back | Input::Menu | Input::Accept) {
                    self.screen = Screen::Library;
                }
                Command::None
            }
            Screen::Admin => Command::None,
        }
    }

    fn library(&mut self, i: Input) -> Command {
        if self.is_empty() {
            if i == Input::Menu {
                self.screen = Screen::QuickMenu;
                self.menu_focus = 0;
            }
            return Command::None;
        }
        let len = self.rows[self.row];
        let col = &mut self.cols[self.row];
        match i {
            Input::Left => *col = col.saturating_sub(1),
            Input::Right => *col = (*col + 1).min(len - 1),
            Input::PageLeft => *col = col.saturating_sub(PAGE),
            Input::PageRight => *col = (*col + PAGE).min(len - 1),
            Input::Up => {
                if let Some(r) = self
                    .row
                    .checked_sub(1)
                    .and_then(|s| self.next_non_empty(s, -1))
                {
                    self.row = r;
                }
            }
            Input::Down => {
                if let Some(r) = self.next_non_empty(self.row + 1, 1) {
                    self.row = r;
                }
            }
            Input::Accept => return self.launch(),
            Input::Favorite => return self.favorite(),
            Input::Back | Input::Alt => {}
            Input::Menu => {
                self.screen = Screen::QuickMenu;
                self.menu_focus = 0;
            }
        }
        Command::None
    }

    fn quick_menu(&mut self, i: Input) -> Command {
        if let Some(item) = self.confirm {
            self.confirm = None;
            return if i == Input::Accept {
                Command::MenuItem(item)
            } else {
                Command::None
            };
        }
        match i {
            Input::Up => self.menu_focus = self.menu_focus.saturating_sub(1),
            Input::Down => self.menu_focus = (self.menu_focus + 1).min(MENU_ITEMS - 1),
            Input::Left | Input::Right
                if matches!(self.menu_focus, menu::VOLUME | menu::BRIGHTNESS) =>
            {
                let delta = if i == Input::Right {
                    MENU_STEP
                } else {
                    -MENU_STEP
                };
                return Command::MenuAdjust {
                    item: self.menu_focus,
                    delta,
                };
            }
            Input::Accept => match self.menu_focus {
                menu::VOLUME | menu::BRIGHTNESS => {}
                menu::SUSPEND | menu::SHUTDOWN => self.confirm = Some(self.menu_focus),
                item => return Command::MenuItem(item),
            },
            Input::Back | Input::Menu => self.screen = Screen::Library,
            _ => {}
        }
        Command::None
    }

    /// Ⓐ na biblioteca abre o detalhe; Ⓐ no detalhe abre o jogo.
    fn launch(&mut self) -> Command {
        if self.screen == Screen::Library {
            self.screen = Screen::Detail;
            return Command::None;
        }
        Command::Launch {
            row: self.row,
            item: self.item(),
        }
    }

    fn favorite(&self) -> Command {
        Command::ToggleFavorite {
            row: self.row,
            item: self.item(),
        }
    }

    fn next_non_empty(&self, from: usize, step: isize) -> Option<usize> {
        let mut r = from as isize;
        while r >= 0 && (r as usize) < self.rows.len() {
            if self.rows[r as usize] > 0 {
                return Some(r as usize);
            }
            r += step;
        }
        None
    }
}

/// Repetição ao segurar uma direção: espera `delay`, depois repete a cada `rate`.
#[derive(Debug)]
pub struct Repeat {
    delay: Duration,
    rate: Duration,
    held: Option<(Input, Duration, Duration)>,
}

impl Default for Repeat {
    fn default() -> Self {
        Self::new(Duration::from_millis(350), Duration::from_millis(70))
    }
}

impl Repeat {
    pub fn new(delay: Duration, rate: Duration) -> Self {
        Self {
            delay,
            rate,
            held: None,
        }
    }

    pub fn press(&mut self, i: Input, now: Duration) {
        if matches!(i, Input::Left | Input::Right | Input::Up | Input::Down) {
            self.held = Some((i, now, now + self.delay));
        }
    }

    pub fn release(&mut self, i: Input) {
        if self.held.map(|h| h.0) == Some(i) {
            self.held = None;
        }
    }

    /// Repetições devidas até `now`.
    pub fn tick(&mut self, now: Duration) -> Vec<Input> {
        let mut out = Vec::new();
        if let Some((i, _, next)) = &mut self.held {
            while *next <= now {
                out.push(*i);
                *next += self.rate;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_and_clamps() {
        let mut n = Nav::new(vec![3]);
        n.input(Input::Left);
        assert_eq!(n.item(), 0);
        for _ in 0..10 {
            n.input(Input::Right);
        }
        assert_eq!(n.item(), 2);
        n.input(Input::PageLeft);
        assert_eq!(n.item(), 0);
    }

    #[test]
    fn rows_skip_empty_and_remember_column() {
        let mut n = Nav::new(vec![0, 10, 0, 4]);
        assert_eq!(n.row(), 1);
        n.input(Input::PageRight);
        assert_eq!(n.item(), 5);
        n.input(Input::Down);
        assert_eq!((n.row(), n.item()), (3, 0));
        n.input(Input::Down);
        assert_eq!(n.row(), 3);
        n.input(Input::Up);
        assert_eq!((n.row(), n.item()), (1, 5));
        n.input(Input::Up);
        assert_eq!(n.row(), 1);
    }

    #[test]
    fn accept_opens_detail_then_launches() {
        let mut n = Nav::new(vec![2]);
        n.input(Input::Right);
        assert_eq!(n.input(Input::Accept), Command::None);
        assert_eq!(n.screen, Screen::Detail);
        n.input(Input::Right);
        assert_eq!(
            n.input(Input::Alt),
            Command::ChangeCover { row: 0, item: 1 }
        );
        assert_eq!(n.input(Input::Accept), Command::Launch { row: 0, item: 1 });
        n.input(Input::Back);
        assert_eq!(n.screen, Screen::Library);
        assert_eq!(
            n.input(Input::Favorite),
            Command::ToggleFavorite { row: 0, item: 1 }
        );
    }

    #[test]
    fn menu_and_empty_library() {
        let mut n = Nav::new(vec![0, 0]);
        assert!(n.is_empty());
        assert_eq!(n.input(Input::Accept), Command::None);
        n.input(Input::Menu);
        assert_eq!(n.screen, Screen::QuickMenu);
        assert_eq!(
            n.input(Input::Right),
            Command::MenuAdjust {
                item: menu::VOLUME,
                delta: MENU_STEP
            }
        );
        n.input(Input::Down);
        assert_eq!(
            n.input(Input::Left),
            Command::MenuAdjust {
                item: menu::BRIGHTNESS,
                delta: -MENU_STEP
            }
        );
        n.input(Input::Down);
        assert_eq!(n.input(Input::Right), Command::None);
        assert_eq!(n.input(Input::Accept), Command::MenuItem(menu::SETTINGS));
        for _ in 0..10 {
            n.input(Input::Down);
        }
        // Desligar pede confirmação; Ⓑ cancela, Ⓐ confirma.
        assert_eq!(n.input(Input::Accept), Command::None);
        assert_eq!(n.confirm, Some(menu::SHUTDOWN));
        assert_eq!(n.input(Input::Back), Command::None);
        assert_eq!(n.screen, Screen::QuickMenu);
        n.input(Input::Accept);
        assert_eq!(n.input(Input::Accept), Command::MenuItem(menu::SHUTDOWN));
        n.input(Input::Back);
        assert_eq!(n.screen, Screen::Library);
    }

    #[test]
    fn set_rows_keeps_position_in_range() {
        let mut n = Nav::new(vec![10]);
        n.input(Input::PageRight);
        n.input(Input::PageRight);
        n.set_rows(vec![3]);
        assert_eq!(n.item(), 2);
    }

    #[test]
    fn repeat_after_delay() {
        let ms = Duration::from_millis;
        let mut r = Repeat::new(ms(300), ms(100));
        r.press(Input::Right, ms(0));
        assert!(r.tick(ms(299)).is_empty());
        assert_eq!(r.tick(ms(300)), vec![Input::Right]);
        assert_eq!(r.tick(ms(520)).len(), 2);
        r.release(Input::Right);
        assert!(r.tick(ms(1000)).is_empty());
        r.press(Input::Accept, ms(0));
        assert!(r.tick(ms(1000)).is_empty());
    }
}
