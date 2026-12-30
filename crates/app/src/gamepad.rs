//! Controle via gilrs (XInput, que funciona com o launcher em segundo plano).
//!
//! Com o launcher na frente, os botões viram comandos da interface, com repetição
//! ao segurar direções. Durante o jogo, só o atalho configurado é ouvido.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gilrs::{Axis, Button, EventType, Gilrs};
use rl_core::nav::{Input, Repeat};
use rl_core::{HoldAction, HoldTracker, Hotkey, PadButton};

use crate::MainWindow;

pub const WINDOW_TITLE: &str = "RogLauncher";
const STICK: f32 = 0.6;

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

fn to_input(b: Button) -> Option<Input> {
    Some(match b {
        Button::DPadLeft => Input::Left,
        Button::DPadRight => Input::Right,
        Button::DPadUp => Input::Up,
        Button::DPadDown => Input::Down,
        Button::South => Input::Accept,
        Button::East => Input::Back,
        Button::North => Input::Favorite,
        Button::West => Input::Alt,
        Button::LeftTrigger => Input::PageLeft,
        Button::RightTrigger => Input::PageRight,
        Button::Start => Input::Menu,
        _ => return None,
    })
}

/// Direção do analógico esquerdo, se passou do limite.
fn stick_dir(x: f32, y: f32) -> Option<Input> {
    if x.abs() < STICK && y.abs() < STICK {
        return None;
    }
    Some(if x.abs() > y.abs() {
        if x > 0.0 {
            Input::Right
        } else {
            Input::Left
        }
    } else if y > 0.0 {
        Input::Up
    } else {
        Input::Down
    })
}

pub fn start(
    ui: slint::Weak<MainWindow>,
    hotkey: Hotkey,
    handle: Rc<dyn Fn(Input)>,
) -> Option<slint::Timer> {
    let mut gilrs = Gilrs::new().ok()?;
    let mut tracker = HoldTracker::default();
    let mut repeat = Repeat::default();
    let mut stick: Option<Input> = None;
    let combo: Vec<Button> = hotkey.buttons.iter().copied().map(to_gilrs).collect();
    let t0 = Instant::now();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(8),
        move || {
            let now = t0.elapsed();
            let in_front = rl_system::window::launcher_is_foreground();
            let combo_held = !combo.is_empty()
                && gilrs
                    .gamepads()
                    .any(|(_, pad)| combo.iter().all(|b| pad.is_pressed(*b)));

            while let Some(ev) = gilrs.next_event() {
                if !in_front {
                    continue;
                }
                match ev.event {
                    // Start sozinho abre o menu; com Select ele é parte do atalho.
                    EventType::ButtonPressed(b, _) if !(combo_held && combo.contains(&b)) => {
                        if let Some(i) = to_input(b) {
                            handle(i);
                            repeat.press(i, now);
                        }
                    }
                    EventType::ButtonReleased(b, _) => {
                        if let Some(i) = to_input(b) {
                            repeat.release(i);
                        }
                    }
                    EventType::AxisChanged(Axis::LeftStickX | Axis::LeftStickY, _, _) => {
                        let pad = gilrs.gamepad(ev.id);
                        let dir =
                            stick_dir(pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY));
                        if dir != stick {
                            if let Some(old) = stick {
                                repeat.release(old);
                            }
                            if let Some(d) = dir {
                                handle(d);
                                repeat.press(d, now);
                            }
                            stick = dir;
                        }
                    }
                    _ => {}
                }
            }
            if in_front {
                for i in repeat.tick(now) {
                    handle(i);
                }
            }

            let Some(action) = tracker.update(&hotkey, combo_held, now.as_millis() as u64) else {
                return;
            };
            let Some(ui) = ui.upgrade() else { return };
            match action {
                HoldAction::ReturnToLauncher => {
                    if !in_front {
                        rl_system::window::bring_to_front(WINDOW_TITLE);
                        ui.set_status(
                            "O jogo continua aberto. Segure de novo para fechá-lo.".into(),
                        );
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
