//! Controle via gilrs (XInput, que funciona com o launcher em segundo plano).
//!
//! Com o launcher na frente, os botões viram teclas da interface.
//! Durante o jogo, só o atalho configurado é ouvido: segurar volta ao launcher
//! e segurar mais tempo fecha o jogo.

use std::time::{Duration, Instant};

use gilrs::{Button, EventType, Gilrs};
use rl_core::{HoldAction, HoldTracker, Hotkey, PadButton};
use slint::platform::Key;
use slint::ComponentHandle;

use crate::MainWindow;

pub const WINDOW_TITLE: &str = "RogLauncher";

fn to_gilrs(b: PadButton) -> Button {
    match b {
        PadButton::Select => Button::Select,
        PadButton::Start => Button::Start,
        PadButton::Lb => Button::LeftTrigger,
        PadButton::Rb => Button::RightTrigger,
        PadButton::L3 => Button::LeftThumb,
        PadButton::R3 => Button::RightThumb,
    }
}

fn ui_key(b: Button) -> Option<slint::SharedString> {
    Some(match b {
        Button::DPadLeft => Key::LeftArrow.into(),
        Button::DPadRight => Key::RightArrow.into(),
        Button::DPadUp => Key::UpArrow.into(),
        Button::DPadDown => Key::DownArrow.into(),
        Button::South => Key::Return.into(),
        Button::East => Key::Escape.into(),
        _ => return None,
    })
}

pub fn start(ui: slint::Weak<MainWindow>, hotkey: Hotkey) -> Option<slint::Timer> {
    let mut gilrs = Gilrs::new().ok()?;
    let mut tracker = HoldTracker::default();
    let combo: Vec<Button> = hotkey.buttons.iter().copied().map(to_gilrs).collect();
    let t0 = Instant::now();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(8),
        move || {
            let in_front = rl_system::window::launcher_is_foreground();
            while let Some(ev) = gilrs.next_event() {
                let EventType::ButtonPressed(b, _) = ev.event else {
                    continue;
                };
                if !in_front || combo.contains(&b) {
                    continue;
                }
                if let (Some(k), Some(ui)) = (ui_key(b), ui.upgrade()) {
                    let w = ui.window();
                    w.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: k.clone() });
                    w.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: k });
                }
            }

            let held = !combo.is_empty()
                && gilrs
                    .gamepads()
                    .any(|(_, pad)| combo.iter().all(|b| pad.is_pressed(*b)));
            let now = t0.elapsed().as_millis() as u64;
            let Some(action) = tracker.update(&hotkey, held, now) else {
                return;
            };
            let Some(ui) = ui.upgrade() else { return };
            match action {
                HoldAction::ReturnToLauncher => {
                    if !in_front {
                        rl_system::window::bring_to_front(WINDOW_TITLE);
                        ui.set_status("Jogo continua aberto. Segure de novo para fechá-lo.".into());
                    }
                }
                HoldAction::CloseGame => {
                    let msg = match rl_system::window::close_foreground_game() {
                        Ok(name) => format!("{name} fechado"),
                        Err(e) => e.to_string(),
                    };
                    rl_system::window::bring_to_front(WINDOW_TITLE);
                    ui.set_status(msg.into());
                }
            }
        },
    );
    Some(timer)
}
