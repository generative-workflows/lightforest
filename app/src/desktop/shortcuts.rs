//! Workspace shortcuts are host policy. Neither the layout nor the views read keys.
use gpui::{Keystroke, Modifiers};
use lightforest_workspace::layout::Direction;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Undo,
    Redo,
    Float,
    Fullscreen,
    Split,
    SwapSplit,
    Balance,
    TileAll,
    FloatAll,
    Focus(Direction),
    Move(Direction),
    Resize(Direction),
    Switch(usize),
    Send(usize),
    SendSilent(usize),
    Cycle(i32),
    CycleWorkspace(i32),
    Center,
    Pseudo,
    Overview,
    Dismiss,
    Help,
}

/// Option leaves macOS Command shortcuts alone. Alt is also available on
/// desktops where the system window manager already consumes Super.
pub fn modified(m: &Modifiers) -> bool {
    if m.platform {
        !cfg!(target_os = "macos")
    } else {
        m.alt
    }
}

pub fn command(key: &Keystroke) -> Option<Command> {
    use Command::*;

    let m = &key.modifiers;
    let primary = if cfg!(target_os = "macos") {
        m.platform && !m.control
    } else {
        m.control && !m.platform
    };
    if primary && !m.alt && !m.function && key.key == "z" {
        return Some(if m.shift { Redo } else { Undo });
    }
    if !modified(m) || m.function {
        return None;
    }

    // GPUI already removes Option from key, whereas key_char may be e.g. "ß".
    // macOS can also deliver Shift+1 as "!" with the Shift flag cleared.
    let name = key.key.as_str();
    let secondary = m.control || (m.platform && m.alt);
    if let [digit] = name.as_bytes() {
        if let b'1'..=b'9' = *digit {
            let index = usize::from(*digit - b'1');
            return Some(match (secondary, m.shift) {
                (true, _) => SendSilent(index),
                (false, true) => Send(index),
                (false, false) => Switch(index),
            });
        }
        if let Some(index) = b"!@#$%^&*(".iter().position(|ch| ch == digit) {
            return Some(if secondary {
                SendSilent(index)
            } else {
                Send(index)
            });
        }
    }

    let direction = match name {
        "left" => Some(Direction::Left),
        "right" => Some(Direction::Right),
        "up" => Some(Direction::Up),
        "down" => Some(Direction::Down),
        _ => None,
    };
    if let Some(dir) = direction {
        return match (secondary, m.shift) {
            (true, true) => None,
            (true, false) => Some(Resize(dir)),
            (false, true) => Some(Move(dir)),
            (false, false) => Some(Focus(dir)),
        };
    }

    Some(match (secondary, m.shift, name) {
        (false, false, "v") | (true, false, "space") => Float,
        (false, false, "f" | "d") => Fullscreen,
        (false, false, "p") => Pseudo,
        (true, false, "c") => Center,
        (false, false, "j") => Split,
        (false, true, "j") => SwapSplit,
        (false, false, "b") => Balance,
        (false, false, "t") => TileAll,
        (false, true, "t") => FloatAll,
        (false, false, ";") => Resize(Direction::Left),
        (false, false, "'") => Resize(Direction::Right),
        (false, false, "`") => Cycle(1),
        (false, true, "`") | (false, false, "~") => Cycle(-1),
        (false, false, "[" | "pageup") => CycleWorkspace(-1),
        (false, false, "]" | "pagedown") => CycleWorkspace(1),
        (false, false, "tab" | "o") => Overview,
        (false, false, "/" | "?") => Help,
        _ => return None,
    })
}
