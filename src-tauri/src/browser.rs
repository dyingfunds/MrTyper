//! The "Browser window" target: MrTyper's own browser, typed into over a
//! private pipe so it works while minimized, covered or on another screen.
//!
//! The browser runs with its own profile, separate from the user's normal
//! one. A session locks onto the tab and the text field that hold the cursor
//! when the countdown ends. Before every key the lock is checked; if the tab
//! closes, the page changes or the cursor leaves the field, the session
//! pauses, and no key ever goes anywhere else.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

pub use crate::browser_native::{KeepAwake, SUPPORTED};
use crate::browser_native as native;
use crate::cdp::{self, CallError, Connection, Press};
use crate::output::{Output, OutputError};
use crate::script::KeyCombo;

const EVENT_STATUS: &str = "browser-status";
const SIGN_IN_URL: &str = "https://accounts.google.com/";
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
const START_TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserState {
    NotInstalled,
    Closed,
    Starting,
    /// Open without a connection, for the user to sign in by hand.
    SigningIn,
    Connected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserStatus {
    pub state: BrowserState,
    /// The title of the tab a session would type into.
    pub tab: Option<String>,
    /// That tab has a text cursor.
    pub ready: bool,
    /// Why the browser isn't open, when that wasn't asked for.
    pub message: Option<String>,
}

impl BrowserStatus {
    fn new(state: BrowserState) -> Self {
        Self {
            state,
            tab: None,
            ready: false,
            message: None,
        }
    }
}

struct HubState {
    connection: Option<Arc<Connection>>,
    status: BrowserStatus,
    /// The tab that last had real keyboard focus. A minimized window has
    /// none, so this is how a session still finds the right tab.
    last_focused: Option<String>,
    /// The user asked MrTyper to close the browser.
    closing: bool,
}

pub struct BrowserHub {
    profile: PathBuf,
    state: Mutex<HubState>,
    /// A session owns the browser; don't look around in its tabs.
    in_session: AtomicBool,
}

const NOT_INSTALLED: &str = "Browser window needs the Brave browser, which isn't installed. Install it from brave.com, or switch to Active window.";

impl BrowserHub {
    pub fn new(profile: PathBuf) -> Self {
        Self {
            profile,
            state: Mutex::new(HubState {
                connection: None,
                status: BrowserStatus::new(BrowserState::Closed),
                last_focused: None,
                closing: false,
            }),
            in_session: AtomicBool::new(false),
        }
    }

    pub fn status(&self) -> BrowserStatus {
        let status = self.lock().status.clone();
        if status.state == BrowserState::Closed && native::find_browser().is_none() {
            return BrowserStatus::new(BrowserState::NotInstalled);
        }
        status
    }

    fn lock(&self) -> MutexGuard<'_, HubState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_status(&self, app: &AppHandle, status: BrowserStatus) {
        {
            let mut state = self.lock();
            if state.status == status {
                return;
            }
            state.status = status;
        }
        let _ = app.emit(EVENT_STATUS, self.status());
    }

    /// Claim the closed browser for a launch, so two clicks can't race.
    fn begin(&self, app: &AppHandle, next: BrowserState) -> Result<PathBuf, String> {
        let program = native::find_browser().ok_or(NOT_INSTALLED)?;
        {
            let mut state = self.lock();
            match state.status.state {
                BrowserState::Closed | BrowserState::NotInstalled => {}
                BrowserState::SigningIn => {
                    return Err("Finish signing in, then close that browser window.".into())
                }
                _ => return Err("MrTyper's browser is already open.".into()),
            }
            if native::profile_in_use(&self.profile) {
                return Err(
                    "MrTyper's browser is still open from before. Close that window, then try again."
                        .into(),
                );
            }
            state.closing = false;
            state.last_focused = None;
            state.status = BrowserStatus::new(next);
        }
        let _ = app.emit(EVENT_STATUS, self.status());
        Ok(program)
    }

    fn arguments(&self) -> Vec<String> {
        vec![
            format!("--user-data-dir={}", self.profile.display()),
            "--no-first-run".into(),
            "--no-default-browser-check".into(),
        ]
    }

    /// Open the browser and connect to it. Blocks until it answers.
    pub fn open(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
        let program = self.begin(app, BrowserState::Starting)?;
        let result = self.connect(app, &program);
        if let Err(message) = &result {
            let mut status = BrowserStatus::new(BrowserState::Closed);
            status.message = Some(message.clone());
            self.lock().connection = None;
            self.set_status(app, status);
        }
        result
    }

    fn connect(self: &Arc<Self>, app: &AppHandle, program: &std::path::Path) -> Result<(), String> {
        let mut arguments = self.arguments();
        // Without this, Windows puts the pages of a hidden window in its
        // lowest priority and efficiency mode.
        arguments.push("--disable-renderer-backgrounding".into());
        let (reader, writer) = native::launch(program, &arguments)
            .map_err(|error| format!("The browser couldn't be started: {error}"))?;

        let hub = Arc::clone(self);
        let handle = app.clone();
        let connection = Arc::new(Connection::new(reader, writer, move || {
            hub.disconnected(&handle);
        }));
        connection
            .call(None, "Browser.getVersion", json!({}), START_TIMEOUT)
            .map_err(|_| "The browser opened but didn't answer. Close it and try again.".to_string())?;

        self.lock().connection = Some(Arc::clone(&connection));
        self.set_status(app, BrowserStatus::new(BrowserState::Connected));
        if !connection.is_open() {
            self.disconnected(app);
            return Err("The browser closed again right away.".into());
        }

        let hub = Arc::clone(self);
        let handle = app.clone();
        thread::spawn(move || hub.watch(&handle, &connection));
        Ok(())
    }

    /// Open the same profile as an ordinary browser, with nothing attached,
    /// so the user can sign in. Reopens it connected once they close it.
    pub fn sign_in(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
        let program = self.begin(app, BrowserState::SigningIn)?;
        let child = Command::new(program)
            .args(self.arguments())
            .arg("--new-window")
            .arg(SIGN_IN_URL)
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                self.set_status(app, BrowserStatus::new(BrowserState::Closed));
                return Err(format!("The browser couldn't be started: {error}"));
            }
        };
        let hub = Arc::clone(self);
        let handle = app.clone();
        thread::spawn(move || {
            let _ = child.wait();
            hub.set_status(&handle, BrowserStatus::new(BrowserState::Closed));
            // The profile is released a moment after the process ends.
            for _ in 0..20 {
                if !native::profile_in_use(&hub.profile) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            if let Err(error) = hub.open(&handle) {
                crate::actions::toast(&handle, "error", "Browser didn't reopen", error);
            }
        });
        Ok(())
    }

    /// Close MrTyper's own browser. Never touches any other.
    pub fn close(&self) {
        let connection = {
            let mut state = self.lock();
            state.closing = true;
            state.connection.clone()
        };
        let Some(connection) = connection else {
            return;
        };
        let _ = connection.call(None, "Browser.close", json!({}), Duration::from_secs(2));
        for _ in 0..30 {
            if !connection.is_open() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        connection.hang_up();
    }

    fn disconnected(&self, app: &AppHandle) {
        let mut status = BrowserStatus::new(BrowserState::Closed);
        {
            let mut state = self.lock();
            // `None` means the launch itself failed, which reports its own error.
            if state.connection.take().is_none() {
                return;
            }
            if !state.closing {
                status.message = Some("The browser was closed.".into());
            }
        }
        self.set_status(app, status);
    }

    /// Follow which tab the user is in, for the status line and for `lock_tab`.
    fn watch(&self, app: &AppHandle, connection: &Arc<Connection>) {
        let mut sessions = HashMap::new();
        while connection.is_open() {
            if !self.in_session.load(Ordering::SeqCst) {
                if let Ok(tabs) = probe_tabs(connection, &mut sessions) {
                    let last = {
                        let mut state = self.lock();
                        if let Some(tab) = tabs.iter().find(|tab| tab.focused) {
                            state.last_focused = Some(tab.id.clone());
                        }
                        state.last_focused.clone()
                    };
                    let mut status = BrowserStatus::new(BrowserState::Connected);
                    match choose_tab(&tabs, last.as_deref()) {
                        Ok(tab) => {
                            status.tab = Some(tab.title.clone());
                            status.ready = true;
                        }
                        Err(_) => {
                            status.tab = tabs
                                .iter()
                                .find(|tab| Some(&tab.id) == last.as_ref())
                                .map(|tab| tab.title.clone());
                        }
                    }
                    let current = self
                        .lock()
                        .connection
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, connection));
                    if current && !self.in_session.load(Ordering::SeqCst) {
                        self.set_status(app, status);
                    }
                }
            }
            thread::sleep(POLL);
        }
    }

    /// Fail early, before the countdown, when there is nothing to type into.
    pub fn ensure_connected(&self) -> Result<(), String> {
        if self.lock().connection.is_some() {
            Ok(())
        } else if native::find_browser().is_none() {
            Err(NOT_INSTALLED.into())
        } else {
            Err("MrTyper's browser isn't open. Press Open browser, click where the text should go, then start.".into())
        }
    }

    /// Lock onto the tab the user left the cursor in.
    pub fn lock_tab(self: &Arc<Self>) -> Result<BrowserOutput, String> {
        self.ensure_connected()?;
        let (connection, last) = {
            let state = self.lock();
            (state.connection.clone(), state.last_focused.clone())
        };
        let connection = connection.ok_or("MrTyper's browser was closed.")?;
        let tabs = probe_tabs(&connection, &mut HashMap::new())
            .map_err(|_| "MrTyper's browser didn't answer.".to_string())?;
        let id = choose_tab(&tabs, last.as_deref())?.id.clone();
        self.in_session.store(true, Ordering::SeqCst);
        // From here on, dropping `output` hands the browser back.
        let mut output = BrowserOutput::new(connection, id, Some(Arc::clone(self)));
        output.attach()?;
        Ok(output)
    }
}

/// The hub of a running app.
pub fn hub(app: &AppHandle) -> Arc<BrowserHub> {
    Arc::clone(app.state::<Arc<BrowserHub>>().inner())
}

// --------------------------------------------------------------------------
// Finding the tab
// --------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tab {
    id: String,
    title: String,
    /// Has real keyboard focus.
    focused: bool,
    visible: bool,
    /// A text field in it has the cursor, or would if the tab had focus.
    cursor: bool,
}

/// Finds the focused text field, looking inside same-origin frames (Google
/// Docs types into one) and shadow roots. Password fields never count.
const FIND_FIELD: &str = r#"
const field = () => {
  let node = document.activeElement;
  for (;;) {
    if (!node) return null;
    if (node.shadowRoot && node.shadowRoot.activeElement) { node = node.shadowRoot.activeElement; continue; }
    if (node.tagName === 'IFRAME' || node.tagName === 'FRAME') {
      let inner = null;
      try { inner = node.contentDocument; } catch {}
      if (!inner) return null;
      node = inner.activeElement;
      continue;
    }
    break;
  }
  const text = node.tagName === 'TEXTAREA' || (node.tagName === 'INPUT' && /^(text|search|url|email|tel|number)$/i.test(node.type));
  const editable = node.isContentEditable || node.ownerDocument.designMode === 'on' || (text && !node.readOnly && !node.disabled);
  return editable ? node : null;
};
"#;

fn probe_tabs(
    connection: &Connection,
    sessions: &mut HashMap<String, String>,
) -> Result<Vec<Tab>, CallError> {
    let targets = connection.call(None, "Target.getTargets", json!({}), CALL_TIMEOUT)?;
    let mut tabs = Vec::new();
    let script = format!(
        "(() => {{ {FIND_FIELD} return {{ focused: document.hasFocus(), visible: document.visibilityState === 'visible', cursor: !!field() }}; }})()"
    );
    for target in targets["targetInfos"].as_array().into_iter().flatten() {
        let (Some(id), Some("page")) = (target["targetId"].as_str(), target["type"].as_str()) else {
            continue;
        };
        let session = match sessions.get(id) {
            Some(session) => session.clone(),
            None => {
                let Ok(session) = attach_session(connection, id) else {
                    continue;
                };
                sessions.insert(id.to_string(), session.clone());
                session
            }
        };
        let seen = match evaluate(connection, &session, &script, None, Duration::from_secs(2)) {
            Ok(seen) => seen,
            Err(CallError::Closed) => return Err(CallError::Closed),
            // Busy, crashed or showing a dialog: not a tab to type into.
            Err(_) => {
                sessions.remove(id);
                Value::Null
            }
        };
        tabs.push(Tab {
            id: id.to_string(),
            title: target["title"].as_str().unwrap_or_default().to_string(),
            focused: seen["focused"] == true,
            visible: seen["visible"] == true,
            cursor: seen["cursor"] == true,
        });
    }
    sessions.retain(|id, _| tabs.iter().any(|tab| &tab.id == id));
    Ok(tabs)
}

/// The one tab a session may type into. Anything unclear is an error, never
/// a guess.
fn choose_tab<'a>(tabs: &'a [Tab], last_focused: Option<&str>) -> Result<&'a Tab, String> {
    const NO_CURSOR: &str =
        "There's no text cursor in MrTyper's browser. Click where the text should go, then start again.";
    let current = tabs
        .iter()
        .find(|tab| tab.focused)
        .or_else(|| tabs.iter().find(|tab| Some(tab.id.as_str()) == last_focused));
    if let Some(tab) = current {
        return if tab.cursor {
            Ok(tab)
        } else {
            Err(NO_CURSOR.into())
        };
    }
    let with_cursor: Vec<&Tab> = tabs.iter().filter(|tab| tab.cursor).collect();
    let on_screen: Vec<&Tab> = with_cursor.iter().copied().filter(|tab| tab.visible).collect();
    match (on_screen.as_slice(), with_cursor.as_slice()) {
        ([tab], _) | ([], [tab]) => Ok(tab),
        (_, []) => Err(NO_CURSOR.into()),
        _ => Err(
            "More than one browser tab has a text cursor. Click in the one you want, then start again."
                .into(),
        ),
    }
}

fn attach_session(connection: &Connection, target: &str) -> Result<String, CallError> {
    connection
        .call(
            None,
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
            CALL_TIMEOUT,
        )?["sessionId"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| CallError::Remote("no session".into()))
}

fn evaluate(
    connection: &Connection,
    session: &str,
    script: &str,
    context: Option<i64>,
    timeout: Duration,
) -> Result<Value, CallError> {
    let mut params = json!({ "expression": script, "returnByValue": true });
    if let Some(context) = context {
        params["contextId"] = json!(context);
    }
    let result = connection.call(Some(session), "Runtime.evaluate", params, timeout)?;
    if result.get("exceptionDetails").is_some() {
        return Err(CallError::Remote("script failed".into()));
    }
    Ok(result["result"]["value"].clone())
}

// --------------------------------------------------------------------------
// Typing into it
// --------------------------------------------------------------------------

/// What is held onto while the lock is good.
struct Hold {
    session: String,
    /// An isolated script world in the page. It disappears with the page, so
    /// a reload or navigation can't go unnoticed.
    context: i64,
}

/// A session's lock on one text field in one tab.
pub struct BrowserOutput {
    connection: Arc<Connection>,
    target: String,
    /// The page locked onto, without its query and fragment.
    page: Option<String>,
    hold: Option<Hold>,
    hub: Option<Arc<BrowserHub>>,
}

/// How often a missing cursor is looked for again before it counts as lost.
/// Editors move focus around for a moment when a shortcut opens a menu.
const CURSOR_TRIES: u32 = 8;
const CURSOR_RETRY: Duration = Duration::from_millis(40);

const TAB_CLOSED: &str =
    "The browser tab was closed, so typing is paused. Stop, open the page again, click where the text ends, then carry on.";
const BROWSER_CLOSED: &str =
    "The browser was closed, so typing is paused. The last key may be missing. Stop, open the browser again, click where the text ends, then carry on.";
const PAGE_CHANGED: &str =
    "The page reloaded or changed, so typing is paused. Go back to it, click where the text ends, then resume.";
const CURSOR_LOST: &str =
    "The text cursor left the field, so typing is paused. Click where the text ends, then resume.";
const NOT_ANSWERING: &str =
    "The browser stopped answering, so typing is paused. The last key may be missing. Check the end of the text, then resume.";

impl BrowserOutput {
    fn new(connection: Arc<Connection>, target: String, hub: Option<Arc<BrowserHub>>) -> Self {
        Self {
            connection,
            target,
            page: None,
            hold: None,
            hub,
        }
    }

    /// Take hold of the field that has the cursor. After an interruption,
    /// only the same page in the same tab will do.
    fn attach(&mut self) -> Result<(), String> {
        self.release();
        let session = attach_session(&self.connection, &self.target).map_err(|e| self.explain(&e))?;
        match self.lock_field(&session) {
            Ok(context) => {
                self.hold = Some(Hold { session, context });
                Ok(())
            }
            Err(message) => {
                self.let_go(&session);
                Err(message)
            }
        }
    }

    fn lock_field(&mut self, session: &str) -> Result<i64, String> {
        // The page keeps behaving as if it had focus, which is what lets it
        // take keys and go on saving while its window is hidden.
        self.call(session, "Emulation.setFocusEmulationEnabled", json!({ "enabled": true }))?;
        let frame = self.call(session, "Page.getFrameTree", json!({}))?["frameTree"]["frame"]["id"].clone();
        let context = self.call(
            session,
            "Page.createIsolatedWorld",
            json!({ "frameId": frame, "worldName": "mrtyper" }),
        )?["executionContextId"]
            .as_i64()
            .ok_or(PAGE_CHANGED)?;

        let script = format!(
            "(() => {{ {FIND_FIELD}
              const page = () => location.href.split('#')[0];
              const locked = field();
              if (!locked || !locked.ownerDocument.hasFocus()) return null;
              const start = page();
              globalThis.mrtyperCheck = () => {{
                if (page() !== start) return 'moved';
                return field() === locked && locked.ownerDocument.hasFocus() ? 'ok' : 'cursor';
              }};
              return start.split('?')[0];
            }})()"
        );
        for attempt in 0..CURSOR_TRIES * 3 {
            if attempt > 0 {
                thread::sleep(CURSOR_RETRY);
            }
            let page = evaluate(&self.connection, session, &script, Some(context), CALL_TIMEOUT)
                .map_err(|error| self.explain(&error))?;
            let Some(page) = page.as_str() else {
                continue;
            };
            if self.page.as_deref().is_some_and(|expected| expected != page) {
                return Err(PAGE_CHANGED.into());
            }
            self.page = Some(page.to_string());
            return Ok(context);
        }
        Err(if self.page.is_some() {
            CURSOR_LOST.into()
        } else {
            "There's no text cursor in MrTyper's browser. Click where the text should go, then start again.".into()
        })
    }

    fn call(&self, session: &str, method: &str, params: Value) -> Result<Value, String> {
        self.connection
            .call(Some(session), method, params, CALL_TIMEOUT)
            .map_err(|error| self.explain(&error))
    }

    /// Turn a protocol error into what happened, for the user.
    fn explain(&self, error: &CallError) -> String {
        match error {
            CallError::Closed => return BROWSER_CLOSED.into(),
            CallError::Timeout => return NOT_ANSWERING.into(),
            CallError::Remote(_) => {}
        }
        let targets = self
            .connection
            .call(None, "Target.getTargets", json!({}), CALL_TIMEOUT);
        match targets {
            Err(CallError::Closed) => BROWSER_CLOSED.into(),
            Err(_) => NOT_ANSWERING.into(),
            Ok(targets) => {
                let open = targets["targetInfos"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|target| target["targetId"] == self.target.as_str());
                if open { PAGE_CHANGED } else { TAB_CLOSED }.into()
            }
        }
    }

    fn interrupt(&mut self, message: String) -> OutputError {
        self.release();
        OutputError::Interrupted(message)
    }

    fn press(&mut self, press: &Press) -> Result<(), OutputError> {
        let Some(hold) = &self.hold else {
            return Err(OutputError::Interrupted(CURSOR_LOST.into()));
        };
        let mut replies = Vec::with_capacity(2);
        let mut failure = None;
        for (method, params) in press.requests() {
            match self.connection.send(Some(&hold.session), method, params) {
                Ok(reply) => replies.push(reply),
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        for reply in replies {
            if let Err(error) = reply.wait(CALL_TIMEOUT) {
                failure.get_or_insert(error);
            }
        }
        match failure {
            None => Ok(()),
            Some(error) => {
                let message = self.explain(&error);
                Err(self.interrupt(message))
            }
        }
    }

    fn release(&mut self) {
        if let Some(hold) = self.hold.take() {
            self.let_go(&hold.session);
        }
    }

    fn let_go(&self, session: &str) {
        let _ = self.connection.send(
            Some(session),
            "Emulation.setFocusEmulationEnabled",
            json!({ "enabled": false }),
        );
        let _ = self
            .connection
            .send(None, "Target.detachFromTarget", json!({ "sessionId": session }));
    }
}

impl Output for BrowserOutput {
    fn check(&mut self) -> Result<(), OutputError> {
        let Some(hold) = &self.hold else {
            // Interrupted earlier, and the user has resumed: take hold again.
            return self.attach().map_err(OutputError::Interrupted);
        };
        for attempt in 0..CURSOR_TRIES {
            if attempt > 0 {
                thread::sleep(CURSOR_RETRY);
            }
            let seen = evaluate(
                &self.connection,
                &hold.session,
                "mrtyperCheck()",
                Some(hold.context),
                CALL_TIMEOUT,
            );
            match seen {
                Ok(seen) if seen == "ok" => return Ok(()),
                Ok(seen) if seen == "moved" => return Err(self.interrupt(PAGE_CHANGED.into())),
                Ok(_) => {}
                Err(error) => {
                    let message = self.explain(&error);
                    return Err(self.interrupt(message));
                }
            }
        }
        Err(self.interrupt(CURSOR_LOST.into()))
    }

    fn send_char(&mut self, character: char) -> Result<(), OutputError> {
        self.press(&cdp::press_for_char(character))
    }

    fn send_backspace(&mut self) -> Result<(), OutputError> {
        self.press(&cdp::press_for_backspace())
    }

    fn send_combo(&mut self, combo: &KeyCombo) -> Result<(), OutputError> {
        let press = cdp::press_for_combo(combo).map_err(OutputError::Failed)?;
        self.press(&press)
    }

    fn compensates(&self) -> bool {
        true
    }
}

impl Drop for BrowserOutput {
    fn drop(&mut self) {
        self.release();
        if let Some(hub) = &self.hub {
            hub.in_session.store(false, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// What the fake browser's tabs look like. Tests change it mid-run.
    struct Fake {
        /// Open tabs: id and address.
        tabs: Vec<(&'static str, String)>,
        cursor: bool,
        /// Grows on every page load, which destroys the script world.
        loads: i64,
        /// Text typed, per tab.
        typed: Vec<(String, String)>,
        /// Hang up instead of answering the next key, after taking it.
        die_on_key: bool,
    }

    fn fake(tabs: &[(&'static str, &str)]) -> (Arc<Connection>, Arc<Mutex<Fake>>) {
        let state = Arc::new(Mutex::new(Fake {
            tabs: tabs.iter().map(|(id, url)| (*id, url.to_string())).collect(),
            cursor: true,
            loads: 1,
            typed: Vec::new(),
            die_on_key: false,
        }));
        let (browser_reads, ours) = std::io::pipe().unwrap();
        let (reads, mut browser_writes) = std::io::pipe().unwrap();
        let shared = Arc::clone(&state);
        thread::spawn(move || {
            for message in BufReader::new(browser_reads).split(0) {
                let request: Value = serde_json::from_slice(&message.unwrap()).unwrap();
                let Some(answer) = shared.lock().unwrap().answer(&request) else {
                    return;
                };
                let mut answer = match answer {
                    Ok(result) => json!({ "result": result }),
                    Err(error) => json!({ "error": { "message": error } }),
                };
                answer["id"] = request["id"].clone();
                let mut bytes = answer.to_string().into_bytes();
                bytes.push(0);
                if browser_writes.write_all(&bytes).is_err() {
                    return;
                }
            }
        });
        (Arc::new(Connection::new(reads, ours, || {})), state)
    }

    impl Fake {
        /// `None` is a crash. Sessions are named after their tab.
        fn answer(&mut self, request: &Value) -> Option<Result<Value, &'static str>> {
            let params = &request["params"];
            let session = request["sessionId"].as_str();
            let url = match session {
                Some(session) => match self.tabs.iter().find(|(id, _)| *id == session) {
                    Some((_, url)) => url.clone(),
                    None => return Some(Err("Session not found")),
                },
                None => String::new(),
            };
            Some(match request["method"].as_str().unwrap() {
                "Target.getTargets" => Ok(json!({ "targetInfos": self.tabs.iter().map(|(id, _)| {
                    json!({ "targetId": id, "type": "page", "title": id })
                }).collect::<Vec<_>>() })),
                "Target.attachToTarget" => {
                    let id = params["targetId"].as_str().unwrap();
                    if self.tabs.iter().any(|(tab, _)| *tab == id) {
                        Ok(json!({ "sessionId": id }))
                    } else {
                        Err("No target")
                    }
                }
                "Page.getFrameTree" => Ok(json!({ "frameTree": { "frame": { "id": "frame" } } })),
                "Page.createIsolatedWorld" => Ok(json!({ "executionContextId": self.loads })),
                "Runtime.evaluate" => {
                    let check = params["expression"] == "mrtyperCheck()";
                    if params["contextId"].as_i64() != Some(self.loads) {
                        return Some(Err("Cannot find context"));
                    }
                    let value = match (check, self.cursor) {
                        (true, true) => json!("ok"),
                        (true, false) => json!("cursor"),
                        (false, true) => json!(url),
                        (false, false) => Value::Null,
                    };
                    Ok(json!({ "result": { "value": value } }))
                }
                "Input.dispatchKeyEvent" | "Input.insertText" => {
                    if let Some(text) = params["text"].as_str() {
                        self.typed.push((session.unwrap().into(), text.into()));
                    }
                    if self.die_on_key {
                        return None;
                    }
                    Ok(json!({}))
                }
                _ => Ok(json!({})),
            })
        }

        fn text(&self) -> String {
            self.typed.iter().map(|(_, text)| text.as_str()).collect()
        }
    }

    fn locked_onto(tab: &str, connection: &Arc<Connection>) -> BrowserOutput {
        let mut output = BrowserOutput::new(Arc::clone(connection), tab.into(), None);
        output.attach().unwrap();
        output
    }

    fn interrupted(result: Result<(), OutputError>) -> String {
        match result {
            Err(OutputError::Interrupted(message)) => message,
            other => panic!("expected an interruption, got {other:?}"),
        }
    }

    fn tab(id: &str, focused: bool, visible: bool, cursor: bool) -> Tab {
        Tab {
            id: id.into(),
            title: id.into(),
            focused,
            visible,
            cursor,
        }
    }

    #[test]
    fn the_focused_tab_wins_then_the_last_focused_one() {
        let tabs = [tab("a", false, true, true), tab("b", true, true, true)];
        assert_eq!(choose_tab(&tabs, Some("a")).unwrap().id, "b");
        // Minimized: nothing has focus, nothing is visible.
        let tabs = [tab("a", false, false, true), tab("b", false, false, true)];
        assert_eq!(choose_tab(&tabs, Some("a")).unwrap().id, "a");
    }

    #[test]
    fn an_unclear_tab_is_refused() {
        let both = [tab("a", false, true, true), tab("b", false, true, true)];
        assert!(choose_tab(&both, None).unwrap_err().contains("More than one"));
        assert!(choose_tab(&[], None).unwrap_err().contains("no text cursor"));
        // The tab in use has no cursor; another one does. Don't type there.
        let other = [tab("a", true, true, false), tab("b", false, false, true)];
        assert!(choose_tab(&other, None).unwrap_err().contains("no text cursor"));
        let one = [tab("a", false, false, false), tab("b", false, false, true)];
        assert_eq!(choose_tab(&one, None).unwrap().id, "b");
    }

    #[test]
    fn keys_go_to_the_locked_tab_only() {
        let (connection, state) = fake(&[("one", "https://a/doc"), ("two", "https://b/doc")]);
        let mut output = locked_onto("two", &connection);
        for character in "Hé\n".chars() {
            output.check().unwrap();
            output.send_char(character).unwrap();
        }
        let state = state.lock().unwrap();
        assert_eq!(state.text(), "Hé\r");
        assert!(state.typed.iter().all(|(tab, _)| tab == "two"));
    }

    #[test]
    fn a_closed_tab_pauses_and_never_moves_to_another() {
        let (connection, state) = fake(&[("one", "https://a/doc"), ("two", "https://a/doc")]);
        let mut output = locked_onto("one", &connection);
        state.lock().unwrap().tabs.remove(0);
        assert_eq!(interrupted(output.check()), TAB_CLOSED);
        // Resuming doesn't help: that tab is gone for good.
        assert_eq!(interrupted(output.check()), TAB_CLOSED);
        assert!(state.lock().unwrap().typed.is_empty());
    }

    #[test]
    fn a_reload_pauses_until_the_same_page_is_back() {
        let (connection, state) = fake(&[("one", "https://a/doc")]);
        let mut output = locked_onto("one", &connection);
        state.lock().unwrap().loads += 1;
        assert_eq!(interrupted(output.check()), PAGE_CHANGED);

        state.lock().unwrap().tabs[0].1 = "https://elsewhere/".into();
        assert_eq!(interrupted(output.check()), PAGE_CHANGED);

        state.lock().unwrap().tabs[0].1 = "https://a/doc".into();
        output.check().unwrap();
        output.send_char('x').unwrap();
        assert_eq!(state.lock().unwrap().text(), "x");
    }

    #[test]
    fn a_lost_cursor_pauses_and_a_click_brings_it_back() {
        let (connection, state) = fake(&[("one", "https://a/doc")]);
        let mut output = locked_onto("one", &connection);
        state.lock().unwrap().cursor = false;
        assert_eq!(interrupted(output.check()), CURSOR_LOST);
        assert_eq!(interrupted(output.check()), CURSOR_LOST);
        state.lock().unwrap().cursor = true;
        output.check().unwrap();
    }

    #[test]
    fn a_crash_during_a_key_never_sends_it_twice() {
        let (connection, state) = fake(&[("one", "https://a/doc")]);
        let mut output = locked_onto("one", &connection);
        state.lock().unwrap().die_on_key = true;
        assert_eq!(interrupted(output.send_char('x')), BROWSER_CLOSED);
        assert_eq!(interrupted(output.check()), BROWSER_CLOSED);
        assert_eq!(state.lock().unwrap().text(), "x");
    }

    #[test]
    fn starting_without_a_cursor_is_refused() {
        let (connection, state) = fake(&[("one", "https://a/doc")]);
        state.lock().unwrap().cursor = false;
        let mut output = BrowserOutput::new(connection, "one".into(), None);
        assert!(output.attach().unwrap_err().contains("no text cursor"));
    }
}
