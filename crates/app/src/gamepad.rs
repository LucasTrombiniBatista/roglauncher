//! Controle via gilrs, traduzido em teclas para a interface.

use std::time::Duration;

use gilrs::{Button, EventType, Gilrs};
use slint::platform::Key;
use slint::ComponentHandle;

use crate::MainWindow;

pub fn start(ui: slint::Weak<MainWindow>) -> Option<slint::Timer> {
    let mut gilrs = Gilrs::new().ok()?;
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(8),
        move || {
            while let Some(ev) = gilrs.next_event() {
                let EventType::ButtonPressed(b, _) = ev.event else {
                    continue;
                };
                let key: Option<slint::SharedString> = match b {
                    Button::DPadLeft => Some(Key::LeftArrow.into()),
                    Button::DPadRight => Some(Key::RightArrow.into()),
                    Button::DPadUp => Some(Key::UpArrow.into()),
                    Button::DPadDown => Some(Key::DownArrow.into()),
                    Button::South => Some(Key::Return.into()),
                    Button::East => Some(Key::Escape.into()),
                    _ => None,
                };
                if let (Some(k), Some(ui)) = (key, ui.upgrade()) {
                    let w = ui.window();
                    w.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: k.clone() });
                    w.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: k });
                }
            }
        },
    );
    Some(timer)
}
