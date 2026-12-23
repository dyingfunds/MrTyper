//! A small Chrome DevTools Protocol client, and the key events it sends.
//!
//! Messages are JSON separated by NUL bytes, the framing of
//! `--remote-debugging-pipe`. The connection only needs something to read and
//! something to write, so tests drive it with a fake browser.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use crate::script::{ComboKey, KeyCombo, NamedKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// The browser closed or crashed.
    Closed,
    /// No answer in time. The request may still have been carried out.
    Timeout,
    /// The browser refused the request.
    Remote(String),
}

#[derive(Default)]
struct Pending {
    closed: bool,
    waiting: HashMap<u64, mpsc::Sender<Value>>,
}

pub struct Connection {
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    pending: Arc<Mutex<Pending>>,
    next_id: AtomicU64,
}

pub struct Reply(mpsc::Receiver<Value>);

impl Reply {
    pub fn wait(self, timeout: Duration) -> Result<Value, CallError> {
        let message = self.0.recv_timeout(timeout).map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => CallError::Timeout,
            mpsc::RecvTimeoutError::Disconnected => CallError::Closed,
        })?;
        match message.get("error") {
            Some(error) => Err(CallError::Remote(
                error["message"].as_str().unwrap_or("unknown").to_string(),
            )),
            None => Ok(message["result"].clone()),
        }
    }
}

impl Connection {
    /// `on_close` runs once, on the reader thread, when the browser goes away.
    pub fn new(
        mut reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        on_close: impl FnOnce() + Send + 'static,
    ) -> Self {
        let pending = Arc::new(Mutex::new(Pending::default()));
        let shared = Arc::clone(&pending);
        thread::spawn(move || {
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 16 * 1024];
            loop {
                let count = match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => count,
                };
                buffer.extend_from_slice(&chunk[..count]);
                while let Some(end) = buffer.iter().position(|&byte| byte == 0) {
                    let message: Vec<u8> = buffer.drain(..=end).collect();
                    let Ok(value) = serde_json::from_slice::<Value>(&message[..end]) else {
                        continue;
                    };
                    if let Some(id) = value["id"].as_u64() {
                        if let Some(sender) = locked(&shared).waiting.remove(&id) {
                            let _ = sender.send(value);
                        }
                    }
                }
            }
            {
                // Dropping the senders wakes every caller with `Closed`.
                let mut pending = locked(&shared);
                pending.closed = true;
                pending.waiting.clear();
            }
            on_close();
        });

        Self {
            writer: Mutex::new(Some(Box::new(writer))),
            pending,
            next_id: AtomicU64::new(1),
        }
    }

    pub fn is_open(&self) -> bool {
        !locked(&self.pending).closed
    }

    /// Send a request without waiting. Requests are handled in order.
    pub fn send(&self, session: Option<&str>, method: &str, params: Value) -> Result<Reply, CallError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        {
            let mut pending = locked(&self.pending);
            if pending.closed {
                return Err(CallError::Closed);
            }
            pending.waiting.insert(id, sender);
        }
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        let mut writer = locked(&self.writer);
        let written = writer
            .as_mut()
            .is_some_and(|writer| writer.write_all(&bytes).and_then(|()| writer.flush()).is_ok());
        if !written {
            locked(&self.pending).waiting.remove(&id);
            return Err(CallError::Closed);
        }
        Ok(Reply(receiver))
    }

    pub fn call(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, CallError> {
        self.send(session, method, params)?.wait(timeout)
    }

    /// Close our end. A browser started with a debugging pipe quits when that
    /// happens, so this also ends one that ignored a polite request.
    pub fn hang_up(&self) {
        locked(&self.writer).take();
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

// --------------------------------------------------------------------------
// Keys
// --------------------------------------------------------------------------

const ALT: u8 = 1;
const CTRL: u8 = 2;
const META: u8 = 4;
const SHIFT: u8 = 8;

/// One press, as the browser wants it described.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Press {
    Key {
        /// What the key means, such as `a`, `<` or `Enter`.
        key: String,
        /// Where it is on a US keyboard, such as `KeyA`.
        code: String,
        virtual_key: u32,
        modifiers: u8,
        /// The text it types, if any.
        text: Option<String>,
    },
    /// A character no US key types: accents, emoji, CJK.
    Insert(String),
}

impl Press {
    /// The requests that make up this press, in order.
    pub fn requests(&self) -> Vec<(&'static str, Value)> {
        match self {
            Press::Insert(text) => vec![("Input.insertText", json!({ "text": text }))],
            Press::Key {
                key,
                code,
                virtual_key,
                modifiers,
                text,
            } => {
                let event = |kind: &str| {
                    json!({
                        "type": kind,
                        "key": key,
                        "code": code,
                        "windowsVirtualKeyCode": virtual_key,
                        "nativeVirtualKeyCode": virtual_key,
                        "modifiers": modifiers,
                    })
                };
                let down = match text {
                    Some(text) => {
                        let mut down = event("keyDown");
                        down["text"] = json!(text);
                        down["unmodifiedText"] = json!(text);
                        down
                    }
                    None => event("rawKeyDown"),
                };
                vec![
                    ("Input.dispatchKeyEvent", down),
                    ("Input.dispatchKeyEvent", event("keyUp")),
                ]
            }
        }
    }
}

/// The US key that types a character: code, virtual key, and the characters
/// it gives without and with Shift.
fn us_key(character: char) -> Option<(String, u32, char, char)> {
    if character.is_ascii_alphabetic() {
        let upper = character.to_ascii_uppercase();
        return Some((
            format!("Key{upper}"),
            u32::from(upper),
            character.to_ascii_lowercase(),
            upper,
        ));
    }
    const DIGITS_SHIFTED: &str = ")!@#$%^&*(";
    for (index, shifted) in DIGITS_SHIFTED.chars().enumerate() {
        let digit = char::from(b'0' + index as u8);
        if character == digit || character == shifted {
            return Some((format!("Digit{digit}"), u32::from(digit), digit, shifted));
        }
    }
    const SYMBOLS: [(char, char, &str, u32); 12] = [
        (' ', ' ', "Space", 0x20),
        (';', ':', "Semicolon", 0xBA),
        ('=', '+', "Equal", 0xBB),
        (',', '<', "Comma", 0xBC),
        ('-', '_', "Minus", 0xBD),
        ('.', '>', "Period", 0xBE),
        ('/', '?', "Slash", 0xBF),
        ('`', '~', "Backquote", 0xC0),
        ('[', '{', "BracketLeft", 0xDB),
        ('\\', '|', "Backslash", 0xDC),
        (']', '}', "BracketRight", 0xDD),
        ('\'', '"', "Quote", 0xDE),
    ];
    SYMBOLS
        .iter()
        .find(|(plain, shifted, ..)| character == *plain || character == *shifted)
        .map(|&(plain, shifted, code, key)| (code.to_string(), key, plain, shifted))
}

pub fn press_for_char(character: char) -> Press {
    match character {
        '\n' | '\r' => press_for_named(NamedKey::Enter, 0),
        '\t' => press_for_named(NamedKey::Tab, 0),
        _ => match us_key(character) {
            Some((code, virtual_key, plain, _)) => Press::Key {
                key: character.to_string(),
                code,
                virtual_key,
                modifiers: if character == plain { 0 } else { SHIFT },
                text: Some(character.to_string()),
            },
            None => Press::Insert(character.to_string()),
        },
    }
}

pub fn press_for_backspace() -> Press {
    press_for_named(NamedKey::Backspace, 0)
}

pub fn press_for_combo(combo: &KeyCombo) -> Result<Press, String> {
    let mut modifiers = 0;
    for (held, bit) in [
        (combo.modifiers.alt, ALT),
        (combo.modifiers.ctrl, CTRL),
        (combo.modifiers.meta, META),
        (combo.modifiers.shift, SHIFT),
    ] {
        if held {
            modifiers |= bit;
        }
    }
    match combo.key {
        ComboKey::Named(named) => Ok(press_for_named(named, modifiers)),
        ComboKey::Char(character) => {
            let (code, virtual_key, plain, shifted) = us_key(character).ok_or_else(|| {
                format!("The shortcut key “{character}” isn't on a US keyboard, which browser typing uses.")
            })?;
            let key = if combo.modifiers.shift { shifted } else { plain };
            Ok(Press::Key {
                key: key.to_string(),
                code,
                virtual_key,
                modifiers,
                // With Ctrl, Alt or Command held, a key is a shortcut.
                text: (modifiers & !SHIFT == 0).then(|| key.to_string()),
            })
        }
    }
}

fn press_for_named(named: NamedKey, modifiers: u8) -> Press {
    let (key, virtual_key) = match named {
        NamedKey::Enter => ("Enter", 0x0D),
        NamedKey::Tab => ("Tab", 0x09),
        NamedKey::Backspace => ("Backspace", 0x08),
        NamedKey::Delete => ("Delete", 0x2E),
        NamedKey::Home => ("Home", 0x24),
        NamedKey::End => ("End", 0x23),
        NamedKey::PageUp => ("PageUp", 0x21),
        NamedKey::PageDown => ("PageDown", 0x22),
        NamedKey::Up => ("ArrowUp", 0x26),
        NamedKey::Down => ("ArrowDown", 0x28),
        NamedKey::Left => ("ArrowLeft", 0x25),
        NamedKey::Right => ("ArrowRight", 0x27),
        NamedKey::Space => ("Space", 0x20),
        NamedKey::F(number) => {
            let number = number.clamp(1, 12);
            return Press::Key {
                key: format!("F{number}"),
                code: format!("F{number}"),
                virtual_key: 0x6F + u32::from(number),
                modifiers,
                text: None,
            };
        }
    };
    let text = match named {
        NamedKey::Enter => Some("\r"),
        NamedKey::Space => Some(" "),
        _ => None,
    };
    Press::Key {
        key: if named == NamedKey::Space { " " } else { key }.to_string(),
        code: key.to_string(),
        virtual_key,
        modifiers,
        text: text.filter(|_| modifiers & !SHIFT == 0).map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::{resolve, Action};
    use std::sync::atomic::AtomicBool;

    fn combo(body: &str) -> Press {
        match resolve(body) {
            Some(Action::Combo(combo)) => press_for_combo(&combo).unwrap(),
            other => panic!("{body} is {other:?}"),
        }
    }

    fn parts(press: Press) -> (String, String, u32, u8, Option<String>) {
        match press {
            Press::Key { key, code, virtual_key, modifiers, text } => {
                (key, code, virtual_key, modifiers, text)
            }
            Press::Insert(text) => panic!("{text} was inserted"),
        }
    }

    #[test]
    fn every_printable_ascii_character_is_a_real_key() {
        for byte in 0x20u8..0x7F {
            let character = char::from(byte);
            let (key, code, virtual_key, modifiers, text) = parts(press_for_char(character));
            assert_eq!(key, character.to_string());
            assert_eq!(text, Some(character.to_string()));
            assert!(!code.is_empty() && virtual_key > 0);
            let shifted = character.is_ascii_uppercase() || "~!@#$%^&*()_+{}|:\"<>?".contains(character);
            assert_eq!(modifiers == SHIFT, shifted, "{character}");
        }
    }

    #[test]
    fn characters_without_a_key_are_inserted_whole() {
        for character in ['é', '日', '🙂', '“'] {
            assert_eq!(press_for_char(character), Press::Insert(character.to_string()));
        }
    }

    #[test]
    fn line_breaks_and_backspace_are_keys() {
        assert_eq!(parts(press_for_char('\n')), ("Enter".into(), "Enter".into(), 13, 0, Some("\r".into())));
        assert_eq!(parts(press_for_backspace()), ("Backspace".into(), "Backspace".into(), 8, 0, None));
        assert_eq!(parts(press_for_char('\t')).4, None);
    }

    #[test]
    fn shortcuts_carry_modifiers_and_type_nothing() {
        assert_eq!(parts(combo("ctrl+b")), ("b".into(), "KeyB".into(), 66, CTRL, None));
        assert_eq!(parts(combo("ctrl+alt+1")), ("1".into(), "Digit1".into(), 49, CTRL | ALT, None));
        assert_eq!(parts(combo("ctrl+shift+8")), ("*".into(), "Digit8".into(), 56, CTRL | SHIFT, None));
        assert_eq!(parts(combo("ctrl+shift+.")), (">".into(), "Period".into(), 190, CTRL | SHIFT, None));
        assert_eq!(parts(combo("ctrl+enter")).4, None);
        assert_eq!(parts(combo("shift+a")).4, Some("A".into()));
        assert_eq!(parts(combo("f5")), ("F5".into(), "F5".into(), 116, 0, None));
    }

    #[test]
    fn a_press_is_a_key_down_then_a_key_up() {
        let requests = press_for_char('A').requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].1["type"], "keyDown");
        assert_eq!(requests[0].1["text"], "A");
        assert_eq!(requests[1].1["type"], "keyUp");
        assert!(requests[1].1.get("text").is_none());
        assert_eq!(combo("ctrl+b").requests()[0].1["type"], "rawKeyDown");
    }

    #[test]
    fn answers_reach_the_right_caller_even_out_of_order() {
        let (browser_reads, ours) = std::io::pipe().unwrap();
        let (reads, mut browser_writes) = std::io::pipe().unwrap();
        let connection = Connection::new(reads, ours, || {});
        let first = connection.send(None, "One", json!({})).unwrap();
        let second = connection.send(Some("s"), "Two", json!({})).unwrap();
        drop(browser_reads);
        // Split across writes, with an event in between.
        browser_writes.write_all(b"{\"id\":2,\"result\":{\"n\":2}}\0{\"method\":\"Event\"}\0{\"id\":1,").unwrap();
        browser_writes.write_all(b"\"error\":{\"message\":\"no\"}}\0").unwrap();
        let wait = Duration::from_secs(5);
        assert_eq!(second.wait(wait).unwrap()["n"], 2);
        assert_eq!(first.wait(wait), Err(CallError::Remote("no".into())));
    }

    #[test]
    fn a_browser_that_goes_away_wakes_every_caller() {
        let (_browser_reads, ours) = std::io::pipe().unwrap();
        let (reads, browser_writes) = std::io::pipe().unwrap();
        let told = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&told);
        let connection = Connection::new(reads, ours, move || flag.store(true, Ordering::SeqCst));
        let waiting = connection.send(None, "One", json!({})).unwrap();
        assert!(connection.is_open());
        drop(browser_writes);
        assert_eq!(waiting.wait(Duration::from_secs(5)), Err(CallError::Closed));
        assert!(!connection.is_open());
        assert!(matches!(connection.send(None, "Two", json!({})), Err(CallError::Closed)));
        for _ in 0..100 {
            if told.load(Ordering::SeqCst) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("on_close never ran");
    }
}
