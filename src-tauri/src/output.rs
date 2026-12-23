//! Where a session's keys go.
//!
//! The engine walks its timing plan against an [`Output`], so typos, pauses,
//! commands and resuming work the same for every target. [`ActiveWindow`]
//! types into whatever window has focus, through `input.rs`. The browser
//! target lives in `browser.rs`.

use crate::input::{self, FocusTarget};
use crate::script::KeyCombo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputError {
    /// Another window took focus. The session ends.
    FocusLost,
    /// The target can't take keys right now. The session pauses, and the
    /// output tries to recover at the first check after the user resumes. A
    /// key that fails this way may have arrived, so it is never sent again.
    Interrupted(String),
    /// The session can't go on.
    Failed(String),
}

pub trait Output {
    /// Whether the next key would land in the right place. Called right
    /// before every key.
    fn check(&mut self) -> Result<(), OutputError>;
    fn send_char(&mut self, character: char) -> Result<(), OutputError>;
    fn send_backspace(&mut self) -> Result<(), OutputError>;
    fn send_combo(&mut self, combo: &KeyCombo) -> Result<(), OutputError>;
    /// True when sending a key takes long enough that the engine should take
    /// it off the next delay to keep the planned pace.
    fn compensates(&self) -> bool {
        false
    }
}

/// The window that had focus when the countdown ended.
pub struct ActiveWindow {
    /// Set when the session should stop once this window loses focus.
    guard: Option<FocusTarget>,
}

impl ActiveWindow {
    pub fn new(guard: Option<FocusTarget>) -> Self {
        Self { guard }
    }
}

impl Output for ActiveWindow {
    fn check(&mut self) -> Result<(), OutputError> {
        match self.guard {
            Some(expected) if input::foreground_target() != Some(expected) => {
                Err(OutputError::FocusLost)
            }
            _ => Ok(()),
        }
    }

    fn send_char(&mut self, character: char) -> Result<(), OutputError> {
        input::send_char(character).map_err(OutputError::Failed)
    }

    fn send_backspace(&mut self) -> Result<(), OutputError> {
        input::send_backspace().map_err(OutputError::Failed)
    }

    fn send_combo(&mut self, combo: &KeyCombo) -> Result<(), OutputError> {
        input::send_combo(combo).map_err(OutputError::Failed)
    }
}
