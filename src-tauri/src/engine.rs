//! The human-paced typing engine.
//!
//! The engine builds a complete timing plan before it starts, then walks it on a
//! dedicated background thread. The UI thread never sleeps: every phase and
//! keystroke is reported through Tauri events.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::browser::{self, KeepAwake};
use crate::hotkeys;
use crate::input;
use crate::mini;
use crate::output::{ActiveWindow, Output, OutputError};
use crate::script::{self, Action, Step};
use crate::settings::{AppSettings, TypingSettings};

const EVENT_PHASE: &str = "typing-phase";
const EVENT_PROGRESS: &str = "typing-progress";
const EVENT_KEYSTROKE: &str = "typing-keystroke";
const EVENT_FINISHED: &str = "typing-finished";

const PHASE_COUNTDOWN: u8 = 1;
const PHASE_TYPING: u8 = 2;
const PHASE_PAUSED: u8 = 3;

const STOP_NONE: u8 = 0;
const STOP_USER: u8 = 1;
const STOP_ESCAPE: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopIntent {
    User,
    Escape,
}

impl StopIntent {
    fn code(self) -> u8 {
        match self {
            StopIntent::User => STOP_USER,
            StopIntent::Escape => STOP_ESCAPE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinishReason {
    Completed,
    Stopped,
    Escape,
    FocusLost,
    Error,
}

impl FinishReason {
    fn as_str(self) -> &'static str {
        match self {
            FinishReason::Completed => "completed",
            FinishReason::Stopped => "stopped",
            FinishReason::Escape => "escape",
            FinishReason::FocusLost => "focusLost",
            FinishReason::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub phase: String,
    pub run_id: Option<u64>,
    pub countdown: Option<u32>,
    pub typed: usize,
    pub total: usize,
    pub wpm: f64,
    pub eta_secs: Option<f64>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PhaseEvent {
    phase: &'static str,
    run_id: u64,
    countdown: Option<u32>,
    total: usize,
    /// The pause came from a `{{hold}}` command in the script.
    held: bool,
    /// Why the session paused by itself, when the target stopped taking keys.
    notice: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent {
    run_id: u64,
    typed: usize,
    total: usize,
    wpm: f64,
    eta_secs: Option<f64>,
    elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct KeystrokeEvent {
    run_id: u64,
    index: usize,
    kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FinishedEvent {
    run_id: u64,
    reason: &'static str,
    typed: usize,
    total: usize,
    elapsed_ms: u64,
    wpm: f64,
    message: Option<String>,
}

struct RunControl {
    id: u64,
    total: usize,
    /// Script characters covered so far, commands included. Drives progress.
    typed: AtomicUsize,
    /// Characters actually typed into the target. Drives the WPM read-out.
    delivered: AtomicUsize,
    phase: AtomicU8,
    countdown: AtomicU8,
    cancel: AtomicBool,
    paused: AtomicBool,
    stop_reason: AtomicU8,
    /// Wakes a waiting worker at once when the session is paused, resumed or
    /// stopped, so it can sleep through each delay instead of polling.
    signal: Condvar,
    signal_lock: Mutex<()>,
}

impl RunControl {
    fn new(id: u64, total: usize) -> Self {
        Self {
            id,
            total,
            typed: AtomicUsize::new(0),
            delivered: AtomicUsize::new(0),
            phase: AtomicU8::new(PHASE_COUNTDOWN),
            countdown: AtomicU8::new(0),
            cancel: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            stop_reason: AtomicU8::new(STOP_NONE),
            signal: Condvar::new(),
            signal_lock: Mutex::new(()),
        }
    }

    /// Wake the worker so it re-checks pause and cancel. Callers change those
    /// flags first; taking the lock means a worker that has just checked them
    /// is already waiting, so the wake-up can't be missed.
    fn wake(&self) {
        let _guard = self
            .signal_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.signal.notify_all();
    }

    /// Wait for `duration`, freezing the countdown while the session is
    /// paused. Returns false as soon as the session is stopped. The thread
    /// sleeps the whole time and is woken by `wake` for a pause, resume or
    /// stop, so an emergency stop is still immediate.
    fn wait(&self, duration: Duration) -> bool {
        let mut remaining = duration;
        let mut guard = self
            .signal_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        loop {
            if self.cancel.load(Ordering::SeqCst) {
                return false;
            }
            if self.paused.load(Ordering::SeqCst) {
                // The timeout is only a safety net; resume and stop wake us.
                guard = self
                    .signal
                    .wait_timeout(guard, Duration::from_millis(250))
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .0;
                continue;
            }
            if remaining.is_zero() {
                return true;
            }
            let slept_from = Instant::now();
            guard = self
                .signal
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
            // Woken early (pause, stop, or spuriously): keep what's left.
            remaining = remaining.saturating_sub(slept_from.elapsed());
        }
    }

    fn pause(&self) -> bool {
        if self.phase.load(Ordering::SeqCst) != PHASE_TYPING {
            return false;
        }
        self.paused.store(true, Ordering::SeqCst);
        self.phase.store(PHASE_PAUSED, Ordering::SeqCst);
        self.wake();
        true
    }

    fn resume(&self) -> bool {
        if self.phase.load(Ordering::SeqCst) != PHASE_PAUSED {
            return false;
        }
        self.paused.store(false, Ordering::SeqCst);
        self.phase.store(PHASE_TYPING, Ordering::SeqCst);
        self.wake();
        true
    }

    fn request_stop(&self, intent: StopIntent) {
        let _ = self.stop_reason.compare_exchange(
            STOP_NONE,
            intent.code(),
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        self.cancel.store(true, Ordering::SeqCst);
        self.wake();
    }

    fn phase_name(&self) -> &'static str {
        match self.phase.load(Ordering::SeqCst) {
            PHASE_TYPING => "typing",
            PHASE_PAUSED => "paused",
            _ => "countdown",
        }
    }

    fn cancelled_reason(&self) -> FinishReason {
        match self.stop_reason.load(Ordering::SeqCst) {
            STOP_ESCAPE => FinishReason::Escape,
            _ => FinishReason::Stopped,
        }
    }
}

pub struct Engine {
    active: Mutex<Option<Arc<RunControl>>>,
    next_id: AtomicU64,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn is_active(&self) -> bool {
        self.lock().is_some()
    }

    pub fn phase(&self) -> Option<&'static str> {
        self.lock().as_ref().map(|run| run.phase_name())
    }

    pub fn status(&self) -> EngineStatus {
        let guard = self.lock();
        let Some(run) = guard.as_ref() else {
            return EngineStatus {
                phase: "idle".into(),
                run_id: None,
                countdown: None,
                typed: 0,
                total: 0,
                wpm: 0.0,
                eta_secs: None,
                elapsed_ms: 0,
            };
        };

        let phase = run.phase_name();
        EngineStatus {
            phase: phase.into(),
            run_id: Some(run.id),
            countdown: if phase == "countdown" {
                Some(u32::from(run.countdown.load(Ordering::SeqCst)))
            } else {
                None
            },
            typed: run.typed.load(Ordering::SeqCst),
            total: run.total,
            wpm: 0.0,
            eta_secs: None,
            elapsed_ms: 0,
        }
    }

    pub fn start(
        self: &Arc<Self>,
        app: AppHandle,
        text: String,
        settings: AppSettings,
        start_at: usize,
    ) -> Result<(), String> {
        let text = normalize_text(&text);
        if text.trim().is_empty() {
            return Err("There is nothing to type yet.".into());
        }

        let total = text.chars().count();
        let mut guard = self.lock();
        if let Some(run) = guard.as_ref() {
            return Err(match run.phase_name() {
                "countdown" => "A countdown is already in progress.".into(),
                "paused" => "A paused session is already open.".into(),
                _ => "A typing session is already running.".into(),
            });
        }

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let run = Arc::new(RunControl::new(id, total));
        *guard = Some(Arc::clone(&run));
        drop(guard);

        let show_mini = settings.mini_window;
        let engine = Arc::clone(self);
        let worker_run = Arc::clone(&run);
        let worker_app = app.clone();
        let worker_settings = settings.clone();

        let spawn = thread::Builder::new()
            .name("mrtyper-typing-engine".into())
            .spawn(move || {
                let outcome =
                    run_session(&worker_app, &worker_run, &text, &worker_settings, start_at);
                engine.finish(worker_app, worker_run, outcome);
            });

        if let Err(error) = spawn {
            self.clear_active(run.id);
            return Err(format!("Could not start the typing thread: {error}"));
        }

        if show_mini {
            mini::show(&app);
        }
        Ok(())
    }

    pub fn stop(&self, intent: StopIntent) {
        if let Some(run) = self.lock().as_ref() {
            run.request_stop(intent);
        }
    }

    pub fn pause(&self, app: &AppHandle) -> Result<(), String> {
        let run = self
            .lock()
            .clone()
            .ok_or_else(|| "There is no active session.".to_string())?;
        if !run.pause() {
            return Err("Typing is not currently in progress.".into());
        }
        emit_phase(app, &run, "paused", None);
        Ok(())
    }

    pub fn resume(&self, app: &AppHandle) -> Result<(), String> {
        let run = self
            .lock()
            .clone()
            .ok_or_else(|| "There is no active session.".to_string())?;
        if !run.resume() {
            return Err("The session is not paused.".into());
        }
        emit_phase(app, &run, "typing", None);
        Ok(())
    }

    fn finish(&self, app: AppHandle, run: Arc<RunControl>, outcome: SessionOutcome) {
        self.clear_active(run.id);
        hotkeys::unregister_escape(&app);
        mini::hide(&app);

        let typed = run.typed.load(Ordering::SeqCst);
        if matches!(outcome.reason, FinishReason::Error) {
            eprintln!(
                "MrTyper: session {} stopped with an error: {}",
                run.id,
                outcome.message.as_deref().unwrap_or("unknown error")
            );
        }
        let event = FinishedEvent {
            run_id: run.id,
            reason: outcome.reason.as_str(),
            typed,
            total: run.total,
            elapsed_ms: outcome.elapsed_ms,
            wpm: outcome.wpm,
            message: outcome.message,
        };
        let _ = app.emit(EVENT_FINISHED, &event);
    }

    fn clear_active(&self, id: u64) {
        let mut guard = self.lock();
        if guard.as_ref().map(|run| run.id) == Some(id) {
            *guard = None;
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Arc<RunControl>>> {
        self.active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

struct SessionOutcome {
    reason: FinishReason,
    elapsed_ms: u64,
    wpm: f64,
    message: Option<String>,
}

fn run_session(
    app: &AppHandle,
    run: &Arc<RunControl>,
    text: &str,
    settings: &AppSettings,
    start_at: usize,
) -> SessionOutcome {
    // A browser session runs while the user works in other apps, where Esc has
    // its own meaning, so it isn't claimed there.
    let in_browser = settings.types_in_browser();
    // Held until the session ends.
    let _keep_awake = in_browser.then(KeepAwake::new);
    if in_browser {
        if let Err(message) = browser::hub(app).ensure_connected() {
            return failed_outcome(message);
        }
    } else {
        // Open the keyboard backend before the countdown, so a missing permission
        // or display backend is reported before the user clicks away.
        match input::prepare() {
            Ok(Some(notice)) => {
                let _ = app.emit(
                    "mrtyper-toast",
                    serde_json::json!({ "kind": "warning", "title": "Limited typing mode", "message": notice }),
                );
            }
            Ok(None) => {}
            Err(message) => {
                return failed_outcome(message);
            }
        }
    }

    if settings.stop_on_esc && !in_browser {
        if let Err(error) = hotkeys::register_escape(app) {
            return SessionOutcome {
                reason: FinishReason::Error,
                elapsed_ms: 0,
                wpm: 0.0,
                message: Some(format!(
                    "The Escape safety key could not be registered ({error}). Turn off “Escape stops instantly” or choose another app conflict and try again."
                )),
            };
        }
    }

    let start_delay = settings.typing.start_delay_secs.max(1);
    for remaining in (1..=start_delay).rev() {
        run.countdown.store(remaining as u8, Ordering::SeqCst);
        emit_phase(app, run, "countdown", Some(remaining));
        if !run.wait(Duration::from_secs(1)) {
            return cancelled_outcome(run, None);
        }
    }

    let mut output: Box<dyn Output> = if in_browser {
        match browser::hub(app).lock_tab() {
            Ok(output) => Box::new(output),
            Err(message) => return failed_outcome(message),
        }
    } else {
        let Some(target) = input::foreground_target() else {
            return failed_outcome(input::NO_TARGET_MESSAGE.into());
        };
        if input::is_own_process(target) {
            return failed_outcome(
                "MrTyper still had focus when the countdown ended. Click into the target window during the head start."
                    .into(),
            );
        }
        Box::new(ActiveWindow::new(settings.stop_on_focus_loss.then_some(target)))
    };

    run.countdown.store(0, Ordering::SeqCst);
    run.phase.store(PHASE_TYPING, Ordering::SeqCst);
    emit_phase(app, run, "typing", None);

    let steps = script::parse(text, settings.script_commands);
    let (skipped, offset) = steps_before(&steps, start_at);
    let mut plan = build_plan(&steps[skipped..], &settings.typing, in_browser, None);
    for entry in &mut plan.entries {
        entry.source_end += offset;
    }
    if offset > 0 {
        run.typed.store(offset, Ordering::SeqCst);
        emit_progress(app, run, offset, 0.0, Some((plan.total_ms / 1000.0).round()), 0);
    }
    let reporter = AppReporter {
        app,
        hotkey_pause: &settings.hotkey_pause,
    };
    type_plan(run, &plan, output.as_mut(), &reporter)
}

/// What a session tells the outside world while it types.
trait Reporter {
    fn keystroke(&self, run: &RunControl, index: usize, kind: &'static str);
    fn progress(&self, run: &RunControl, typed: usize, wpm: f64, eta_secs: f64, elapsed_ms: u64);
    /// The script asked to wait for the user.
    fn holding(&self, run: &RunControl);
    /// The target stopped taking keys and the session paused.
    fn interrupted(&self, run: &RunControl, message: &str);
}

struct AppReporter<'a> {
    app: &'a AppHandle,
    hotkey_pause: &'a str,
}

impl Reporter for AppReporter<'_> {
    fn keystroke(&self, run: &RunControl, index: usize, kind: &'static str) {
        emit_keystroke(self.app, run, index, kind);
    }

    fn progress(&self, run: &RunControl, typed: usize, wpm: f64, eta_secs: f64, elapsed_ms: u64) {
        emit_progress(self.app, run, typed, wpm, Some(eta_secs), elapsed_ms);
    }

    fn holding(&self, run: &RunControl) {
        emit_paused(self.app, run, true, None);
        crate::actions::toast(
            self.app,
            "info",
            "Holding",
            format!(
                "The script asked to wait. Press {} to carry on.",
                self.hotkey_pause
            ),
        );
    }

    fn interrupted(&self, run: &RunControl, message: &str) {
        emit_paused(self.app, run, false, Some(message.to_string()));
        crate::actions::toast(self.app, "warning", "Typing paused", message.to_string());
    }
}

/// Keeps the planned pace when sending a key takes time of its own, by taking
/// what was spent off the following delays. Off for targets that take keys
/// instantly, whose timing stays exactly as planned.
struct Pacer {
    enabled: bool,
    owed_ms: f64,
    /// When the last wait ended.
    since: Instant,
}

impl Pacer {
    /// More than this isn't made up for, so a hiccup never turns into a burst.
    const MAX_OWED_MS: f64 = 60.0;

    fn new(enabled: bool) -> Self {
        Self {
            enabled,
            owed_ms: 0.0,
            since: Instant::now(),
        }
    }

    fn owe(&mut self, spent_ms: f64) {
        self.owed_ms = (self.owed_ms + spent_ms).clamp(0.0, Self::MAX_OWED_MS);
    }

    /// How long to wait for a planned delay: always at least half of it.
    fn shorten(&mut self, delay_ms: f64) -> f64 {
        let paid = self.owed_ms.min(delay_ms * 0.5);
        self.owed_ms -= paid;
        delay_ms - paid
    }

    /// Wait out a planned delay. Returns false once the session is stopped.
    fn wait(&mut self, run: &RunControl, delay_ms: f64) -> bool {
        if !self.enabled {
            return run.wait(duration_ms(delay_ms));
        }
        self.owe(self.since.elapsed().as_secs_f64() * 1000.0);
        let delay_ms = self.shorten(delay_ms);
        let started = Instant::now();
        let carry_on = run.wait(duration_ms(delay_ms));
        let late = started.elapsed().as_secs_f64() * 1000.0 - delay_ms;
        // A long overrun was a pause, not a slow timer.
        if late < Self::MAX_OWED_MS {
            self.owe(late);
        }
        self.since = Instant::now();
        carry_on
    }
}

/// Walk the plan, sending every key to `output`.
fn type_plan(
    run: &RunControl,
    plan: &TypingPlan,
    output: &mut dyn Output,
    reporter: &dyn Reporter,
) -> SessionOutcome {
    let typing_started = Instant::now();
    let mut pacer = Pacer::new(output.compensates());

    // Deal with a target that didn't take a key or can't take the next one:
    // either the session pauses until the user resumes it, or it ends.
    let trouble = |error: OutputError| -> Option<SessionOutcome> {
        match error {
            OutputError::FocusLost => Some(focus_lost_outcome(run, typing_started)),
            OutputError::Failed(message) => Some(error_outcome(message, typing_started, run)),
            OutputError::Interrupted(message) => {
                if run.pause() {
                    reporter.interrupted(run, &message);
                }
                None
            }
        }
    };

    // Wait, then make sure the session may go on: it wasn't cancelled, and the
    // target can take a key. A pause can begin at any point in the delay, so
    // the target is checked after the wait, right before the next key is sent.
    let checkpoint = |pacer: &mut Pacer,
                      output: &mut dyn Output,
                      delay_ms: f64|
     -> Option<SessionOutcome> {
        if !pacer.wait(run, delay_ms) {
            return Some(cancelled_outcome(run, Some(typing_started)));
        }
        loop {
            if !run.wait(Duration::ZERO) {
                return Some(cancelled_outcome(run, Some(typing_started)));
            }
            match output.check() {
                Ok(()) => return None,
                Err(error) => {
                    if let Some(outcome) = trouble(error) {
                        return Some(outcome);
                    }
                }
            }
        }
    };

    for (index, entry) in plan.entries.iter().enumerate() {
        if let Some(outcome) = checkpoint(&mut pacer, output, entry.pre_delay_ms) {
            return outcome;
        }

        if let Some(typo) = &entry.typo {
            for (position, &key) in typo.keys.iter().enumerate() {
                if position > 0 {
                    let gap = typo.gaps_ms[position - 1];
                    if let Some(outcome) = checkpoint(&mut pacer, output, gap) {
                        return outcome;
                    }
                }
                if let Some(outcome) = output.send_char(key).err().and_then(trouble) {
                    return outcome;
                }
                if position == 0 {
                    reporter.keystroke(run, entry.source_end, "typo");
                }
            }
            if let Some(outcome) = checkpoint(&mut pacer, output, typo.reaction_ms) {
                return outcome;
            }
            for remaining in (0..typo.keys.len()).rev() {
                if let Some(outcome) = output.send_backspace().err().and_then(trouble) {
                    return outcome;
                }
                if remaining == 0 {
                    reporter.keystroke(run, entry.source_end, "correction");
                }
                if let Some(outcome) = checkpoint(&mut pacer, output, typo.backspace_ms) {
                    return outcome;
                }
            }
        }

        let sent = match entry.action {
            Action::Char(character) => output.send_char(character),
            Action::Combo(combo) => output.send_combo(&combo),
            Action::Pause(_) => Ok(()),
            Action::Hold => {
                // Waits in the next checkpoint until the user resumes; the
                // target is checked again before the following key.
                if run.pause() {
                    reporter.holding(run);
                }
                Ok(())
            }
        };
        if let Some(outcome) = sent.err().and_then(trouble) {
            return outcome;
        }
        if matches!(entry.action, Action::Char(_)) {
            run.delivered.fetch_add(1, Ordering::SeqCst);
        }

        run.typed.store(entry.source_end, Ordering::SeqCst);
        if !matches!(entry.action, Action::Pause(_) | Action::Hold) {
            reporter.keystroke(run, entry.source_end, "key");
        }

        let elapsed = typing_started.elapsed();
        let wpm = compute_wpm(run.delivered.load(Ordering::SeqCst), elapsed);
        let completed_ms = plan
            .completed_ms
            .get(index)
            .copied()
            .unwrap_or(plan.total_ms);
        let eta = ((plan.total_ms - completed_ms).max(0.0) / 1000.0).round();
        reporter.progress(run, entry.source_end, wpm, eta, elapsed.as_millis() as u64);

        if !pacer.wait(run, entry.post_delay_ms) {
            return cancelled_outcome(run, Some(typing_started));
        }
    }

    let elapsed = typing_started.elapsed();
    SessionOutcome {
        reason: FinishReason::Completed,
        elapsed_ms: elapsed.as_millis() as u64,
        wpm: compute_wpm(run.delivered.load(Ordering::SeqCst), elapsed),
        message: None,
    }
}

/// How many whole steps lie before `start_at`, and how many script
/// characters they cover. A start inside a command snaps back to the start of
/// that command, so a command is never cut in half.
fn steps_before(steps: &[Step], start_at: usize) -> (usize, usize) {
    let mut covered = 0usize;
    for (index, step) in steps.iter().enumerate() {
        if covered + step.source_len > start_at {
            return (index, covered);
        }
        covered += step.source_len;
    }
    (steps.len(), covered)
}

/// The session never got to type.
fn failed_outcome(message: String) -> SessionOutcome {
    SessionOutcome {
        reason: FinishReason::Error,
        elapsed_ms: 0,
        wpm: 0.0,
        message: Some(message),
    }
}

fn cancelled_outcome(run: &RunControl, started: Option<Instant>) -> SessionOutcome {
    let elapsed = started.map(|time| time.elapsed()).unwrap_or_default();
    SessionOutcome {
        reason: run.cancelled_reason(),
        elapsed_ms: elapsed.as_millis() as u64,
        wpm: compute_wpm(run.delivered.load(Ordering::SeqCst), elapsed),
        message: None,
    }
}

fn focus_lost_outcome(run: &RunControl, started: Instant) -> SessionOutcome {
    let elapsed = started.elapsed();
    SessionOutcome {
        reason: FinishReason::FocusLost,
        elapsed_ms: elapsed.as_millis() as u64,
        wpm: compute_wpm(run.delivered.load(Ordering::SeqCst), elapsed),
        message: Some("MrTyper stopped because the target window lost focus.".into()),
    }
}

fn error_outcome(error: String, started: Instant, run: &RunControl) -> SessionOutcome {
    let elapsed = started.elapsed();
    SessionOutcome {
        reason: FinishReason::Error,
        elapsed_ms: elapsed.as_millis() as u64,
        wpm: compute_wpm(run.delivered.load(Ordering::SeqCst), elapsed),
        message: Some(error),
    }
}

fn emit_phase(app: &AppHandle, run: &RunControl, phase: &'static str, countdown: Option<u32>) {
    let _ = app.emit(
        EVENT_PHASE,
        PhaseEvent {
            phase,
            run_id: run.id,
            countdown,
            total: run.total,
            held: false,
            notice: None,
        },
    );
}

fn emit_paused(app: &AppHandle, run: &RunControl, held: bool, notice: Option<String>) {
    let _ = app.emit(
        EVENT_PHASE,
        PhaseEvent {
            phase: "paused",
            run_id: run.id,
            countdown: None,
            total: run.total,
            held,
            notice,
        },
    );
}

fn emit_progress(
    app: &AppHandle,
    run: &RunControl,
    typed: usize,
    wpm: f64,
    eta_secs: Option<f64>,
    elapsed_ms: u64,
) {
    let _ = app.emit(
        EVENT_PROGRESS,
        ProgressEvent {
            run_id: run.id,
            typed,
            total: run.total,
            wpm,
            eta_secs,
            elapsed_ms,
        },
    );
}

fn emit_keystroke(app: &AppHandle, run: &RunControl, index: usize, kind: &'static str) {
    let _ = app.emit(
        EVENT_KEYSTROKE,
        KeystrokeEvent {
            run_id: run.id,
            index,
            kind,
        },
    );
}

fn compute_wpm(typed: usize, elapsed: Duration) -> f64 {
    if typed == 0 || elapsed.as_secs_f64() <= 0.0 {
        return 0.0;
    }
    let minutes = elapsed.as_secs_f64() / 60.0;
    let wpm = (typed as f64 / 5.0) / minutes;
    (wpm.clamp(0.0, 999.0) * 10.0).round() / 10.0
}

pub fn normalize_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// --------------------------------------------------------------------------
// Human timing plan
// --------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct TypoPlan {
    /// Keys typed by mistake: the slip itself, then any characters typed
    /// before it was noticed. All of them are erased again.
    keys: Vec<char>,
    /// Delay before each key in `keys` after the first.
    gaps_ms: Vec<f64>,
    /// The beat between the last mistaken key and the first backspace.
    reaction_ms: f64,
    /// Time after each backspace.
    backspace_ms: f64,
}

impl TypoPlan {
    fn duration_ms(&self) -> f64 {
        self.gaps_ms.iter().sum::<f64>()
            + self.reaction_ms
            + self.backspace_ms * self.keys.len() as f64
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypoKind {
    /// A neighbouring QWERTY key instead of the right one.
    Neighbor,
    /// Two letters in the wrong order ("teh").
    Swap,
    /// The letter pressed twice.
    Double,
    /// The letter left out.
    Skip,
}

#[derive(Debug, Clone)]
struct PlannedStep {
    action: Action,
    /// Script characters covered once this step is done.
    source_end: usize,
    pre_delay_ms: f64,
    post_delay_ms: f64,
    typo: Option<TypoPlan>,
}

#[derive(Debug, Clone)]
struct TypingPlan {
    entries: Vec<PlannedStep>,
    /// Planned time (ms) consumed by the entry at the same index, including
    /// any typo and its correction. Used for a stable ETA read-out.
    completed_ms: Vec<f64>,
    total_ms: f64,
}

/// How much slower than normal the first key of a warm-up is.
const WARMUP_SLOWDOWN: f64 = 0.6;

/// With `fix_within_word`, a slip is always noticed before the word ends. Web
/// editors autocorrect a finished word (Google Docs turns "morningss)" into
/// "mormons)"), and the backspaces would then erase the wrong letters.
fn build_plan(
    steps: &[Step],
    settings: &TypingSettings,
    fix_within_word: bool,
    seed: Option<u64>,
) -> TypingPlan {
    let total_chars = steps
        .iter()
        .filter(|step| matches!(step.action, Action::Char(_)))
        .count();
    let mut rng = match seed {
        Some(seed) => StdRng::seed_from_u64(seed),
        None => StdRng::from_entropy(),
    };

    let mut entries = Vec::with_capacity(steps.len());
    let mut completed_ms = Vec::with_capacity(steps.len());
    let mut cumulative_ms = 0.0f64;
    let mut source_end = 0usize;
    let mut char_index = 0usize;
    let mut previous_char: Option<char> = None;

    let mut burst_start: Option<usize> = None;
    let mut burst_length = 0usize;
    let mut next_burst_at = rng.gen_range(28..58usize);

    for (step_index, step) in steps.iter().enumerate() {
        source_end += step.source_len;

        let (pre_delay_ms, post_delay_ms, typo) = match step.action {
            Action::Pause(milliseconds) => (milliseconds as f64, 0.0, None),
            // The wait is the user's; it has no planned length.
            Action::Hold => (0.0, 0.0, None),
            Action::Combo(_) => {
                // Reaching for a shortcut takes a moment longer than a key, and
                // the app needs a beat to apply it before typing resumes.
                let reach = base_char_delay(settings, &mut rng) + rng.gen_range(90.0..=220.0);
                (reach, rng.gen_range(140.0..=280.0), None)
            }
            Action::Char(ch) => {
                let index = char_index;
                char_index += 1;
                let mut pre_delay_ms = base_char_delay(settings, &mut rng);

                if settings.burst_enabled {
                    if burst_start.is_none() && index >= next_burst_at {
                        burst_start = Some(index);
                        burst_length = rng.gen_range(8..=24usize);
                    }

                    if let Some(start) = burst_start {
                        if index < start + burst_length {
                            let progress = if burst_length <= 1 {
                                0.5
                            } else {
                                (index - start) as f64 / (burst_length - 1) as f64
                            };
                            let surge = (std::f64::consts::PI * progress).sin()
                                * (settings.burst_intensity / 100.0)
                                * 0.62;
                            pre_delay_ms /= 1.0 + surge.max(0.0);
                        } else {
                            burst_start = None;
                            next_burst_at = index + rng.gen_range(24..=70usize);
                        }
                    }
                }

                if settings.fatigue_enabled && total_chars > 1 {
                    let progress = index as f64 / (total_chars - 1) as f64;
                    pre_delay_ms *= 1.0 + (settings.fatigue_drift / 100.0) * progress;
                }

                if settings.warmup_enabled {
                    let length = settings.warmup_chars.max(1) as usize;
                    if index < length {
                        let remaining = 1.0 - index as f64 / length as f64;
                        pre_delay_ms *= 1.0 + WARMUP_SLOWDOWN * remaining;
                    }
                }

                if settings.capital_enabled
                    && ch.is_uppercase()
                    && !previous_char.is_some_and(char::is_uppercase)
                {
                    pre_delay_ms += settings.capital_extra_ms as f64 * rng.gen_range(0.6..=1.4);
                }

                let mut post_delay_ms = 0.0;
                if settings.punctuation_enabled {
                    if let Some(weight) = punctuation_weight(ch) {
                        post_delay_ms += base_char_delay(settings, &mut rng)
                            * (settings.punctuation_factor - 1.0)
                            * weight;
                    }
                }

                if settings.word_pause_enabled && ch == ' ' && previous_char != Some(' ') {
                    post_delay_ms += settings.word_pause_ms as f64 * rng.gen_range(0.4..=1.6);
                }

                if ch == '\n' {
                    if settings.line_break_enabled {
                        post_delay_ms += settings.line_break_extra_ms as f64
                            + rng.gen_range(0.0..=settings.line_break_extra_ms as f64 * 0.32);
                    }
                    if settings.paragraph_enabled && previous_char == Some('\n') {
                        post_delay_ms +=
                            settings.paragraph_extra_ms as f64 * rng.gen_range(1.0..=1.35);
                    }
                }

                if settings.thinking_enabled
                    && index > 0
                    && index.is_multiple_of(settings.thinking_every_chars.max(1) as usize)
                    && rng.gen_bool(0.7)
                {
                    let maximum = settings.thinking_pause_max_ms as f64;
                    let minimum = (maximum * 0.35).max(300.0);
                    post_delay_ms += rng.gen_range(minimum..=maximum);
                }

                let typo = if settings.typos_enabled {
                    typo_for(steps, step_index, settings, fix_within_word, &mut rng)
                } else {
                    None
                };

                previous_char = Some(ch);
                (pre_delay_ms.max(6.0), post_delay_ms.max(0.0), typo)
            }
        };

        let typo_ms = typo.as_ref().map(TypoPlan::duration_ms).unwrap_or(0.0);
        cumulative_ms += pre_delay_ms + post_delay_ms + typo_ms;

        entries.push(PlannedStep {
            action: step.action,
            source_end,
            pre_delay_ms,
            post_delay_ms,
            typo,
        });
        completed_ms.push(cumulative_ms);
    }

    TypingPlan {
        entries,
        completed_ms,
        total_ms: cumulative_ms,
    }
}

fn base_char_delay(settings: &TypingSettings, rng: &mut impl Rng) -> f64 {
    let min_wpm = settings.min_wpm.max(1.0);
    let max_wpm = settings.max_wpm.max(min_wpm);
    let fastest_delay = 12_000.0 / max_wpm;
    let slowest_delay = 12_000.0 / min_wpm;
    let center = (fastest_delay + slowest_delay) / 2.0;
    let spread = ((slowest_delay - fastest_delay) / 2.0) * (settings.randomness / 100.0);
    let jitter = rng.gen_range(-1.0f64..=1.0f64) * spread;
    (center + jitter).max(6.0)
}

fn punctuation_weight(character: char) -> Option<f64> {
    match character {
        '.' | '!' | '?' => Some(1.0),
        ';' | ':' => Some(0.62),
        ',' => Some(0.48),
        _ => None,
    }
}

/// The character typed at `index`, if that step types one.
fn char_at(steps: &[Step], index: usize) -> Option<char> {
    match steps.get(index)?.action {
        Action::Char(character) => Some(character),
        _ => None,
    }
}

fn typo_for(
    steps: &[Step],
    index: usize,
    settings: &TypingSettings,
    fix_within_word: bool,
    rng: &mut impl Rng,
) -> Option<TypoPlan> {
    let character = char_at(steps, index)?;
    let chance = settings.typo_chance;
    if !character.is_ascii_alphabetic()
        || !(0.0..=100.0).contains(&chance)
        || !rng.gen_bool(chance / 100.0)
    {
        return None;
    }

    let next = char_at(steps, index + 1).filter(char::is_ascii_alphabetic);
    let mut kinds = Vec::with_capacity(4);
    if settings.typo_neighbor {
        kinds.push(TypoKind::Neighbor);
    }
    if settings.typo_swap && next.is_some_and(|next| next != character) {
        kinds.push(TypoKind::Swap);
    }
    if settings.typo_double {
        kinds.push(TypoKind::Double);
    }
    if settings.typo_skip && next.is_some() {
        kinds.push(TypoKind::Skip);
    }
    if kinds.is_empty() {
        return None;
    }

    let (mut keys, resume_at) = match kinds[rng.gen_range(0..kinds.len())] {
        TypoKind::Neighbor => {
            let neighbors = qwerty_neighbors(character.to_ascii_lowercase())?;
            let neighbor = neighbors[rng.gen_range(0..neighbors.len())];
            let wrong = if character.is_ascii_uppercase() {
                neighbor.to_ascii_uppercase()
            } else {
                neighbor
            };
            (vec![wrong], index + 1)
        }
        TypoKind::Swap => (vec![next?, character], index + 2),
        TypoKind::Double => (vec![character, character], index + 1),
        TypoKind::Skip => (vec![next?], index + 2),
    };

    // Sometimes the slip is only noticed a few keys later.
    let late_chance = (settings.late_notice_chance / 100.0).clamp(0.0, 1.0);
    if rng.gen_bool(late_chance) {
        let extra = rng.gen_range(1..=3usize);
        for offset in 0..extra {
            match char_at(steps, resume_at + offset) {
                Some(follow) if fix_within_word && !follow.is_alphabetic() => break,
                Some(follow) if follow != '\n' && follow != '\t' => keys.push(follow),
                _ => break,
            }
        }
    }

    let gaps_ms = (1..keys.len())
        .map(|_| base_char_delay(settings, rng))
        .collect();
    Some(TypoPlan {
        keys,
        gaps_ms,
        reaction_ms: settings.typo_reaction_ms as f64 * rng.gen_range(0.6..=1.4),
        backspace_ms: settings.backspace_ms as f64 * rng.gen_range(0.75..=1.25),
    })
}

fn qwerty_neighbors(character: char) -> Option<&'static [char]> {
    match character {
        'q' => Some(&['w', 'a']),
        'w' => Some(&['q', 'e', 's', 'a']),
        'e' => Some(&['w', 'r', 'd', 's']),
        'r' => Some(&['e', 't', 'f', 'd']),
        't' => Some(&['r', 'y', 'g', 'f']),
        'y' => Some(&['t', 'u', 'h', 'g']),
        'u' => Some(&['y', 'i', 'j', 'h']),
        'i' => Some(&['u', 'o', 'k', 'j']),
        'o' => Some(&['i', 'p', 'l', 'k']),
        'p' => Some(&['o', 'l']),
        'a' => Some(&['q', 'w', 's', 'z']),
        's' => Some(&['a', 'w', 'e', 'd', 'x', 'z']),
        'd' => Some(&['s', 'e', 'r', 'f', 'c', 'x']),
        'f' => Some(&['d', 'r', 't', 'g', 'v', 'c']),
        'g' => Some(&['f', 't', 'y', 'h', 'b', 'v']),
        'h' => Some(&['g', 'y', 'u', 'j', 'n', 'b']),
        'j' => Some(&['h', 'u', 'i', 'k', 'm', 'n']),
        'k' => Some(&['j', 'i', 'o', 'l', 'm']),
        'l' => Some(&['k', 'o', 'p']),
        'z' => Some(&['a', 's', 'x']),
        'x' => Some(&['z', 's', 'd', 'c']),
        'c' => Some(&['x', 'd', 'f', 'v']),
        'v' => Some(&['c', 'f', 'g', 'b']),
        'b' => Some(&['v', 'g', 'h', 'n']),
        'n' => Some(&['b', 'h', 'j', 'm']),
        'm' => Some(&['n', 'j', 'k']),
        _ => None,
    }
}

fn duration_ms(milliseconds: f64) -> Duration {
    Duration::from_secs_f64(milliseconds.max(0.0) / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::KeyCombo;
    use std::collections::VecDeque;

    /// An output that writes down what it's sent and fails when told to.
    #[derive(Default)]
    struct Recorder {
        sent: String,
        /// Answers for the coming checks; after that, every check passes.
        checks: VecDeque<Result<(), OutputError>>,
        /// Fail this send (counted from zero), after taking the key.
        fail_send: Option<(usize, OutputError)>,
        sends: usize,
        compensates: bool,
    }

    impl Recorder {
        fn take(&mut self, key: &str) -> Result<(), OutputError> {
            self.sent.push_str(key);
            self.sends += 1;
            match &self.fail_send {
                Some((at, error)) if *at + 1 == self.sends => Err(error.clone()),
                _ => Ok(()),
            }
        }
    }

    impl Output for Recorder {
        fn check(&mut self) -> Result<(), OutputError> {
            self.checks.pop_front().unwrap_or(Ok(()))
        }
        fn send_char(&mut self, character: char) -> Result<(), OutputError> {
            self.take(&character.to_string())
        }
        fn send_backspace(&mut self) -> Result<(), OutputError> {
            self.take("<")
        }
        fn send_combo(&mut self, _combo: &KeyCombo) -> Result<(), OutputError> {
            self.take("#")
        }
        fn compensates(&self) -> bool {
            self.compensates
        }
    }

    /// Resumes the session as soon as it pauses, and keeps the reasons.
    #[derive(Default)]
    struct Resumer {
        reasons: Mutex<Vec<String>>,
        stop_instead: bool,
    }

    impl Reporter for Resumer {
        fn keystroke(&self, _: &RunControl, _: usize, _: &'static str) {}
        fn progress(&self, _: &RunControl, _: usize, _: f64, _: f64, _: u64) {}
        fn holding(&self, run: &RunControl) {
            self.interrupted(run, "hold");
        }
        fn interrupted(&self, run: &RunControl, message: &str) {
            self.reasons.lock().unwrap().push(message.into());
            if self.stop_instead {
                run.request_stop(StopIntent::User);
            } else {
                assert!(run.resume());
            }
        }
    }

    fn fast(text: &str, settings: &TypingSettings) -> TypingPlan {
        let mut plan = build(text, settings, 7);
        for entry in &mut plan.entries {
            entry.pre_delay_ms = 0.0;
            entry.post_delay_ms = 0.0;
            if let Some(typo) = &mut entry.typo {
                typo.gaps_ms.iter_mut().for_each(|gap| *gap = 0.0);
                typo.reaction_ms = 0.0;
                typo.backspace_ms = 0.0;
            }
        }
        plan
    }

    fn typing_run(plan: &TypingPlan) -> RunControl {
        let run = RunControl::new(1, plan.entries.last().map_or(0, |entry| entry.source_end));
        run.phase.store(PHASE_TYPING, Ordering::SeqCst);
        run
    }

    /// What the target's text ends up as.
    fn result_of(sent: &str) -> String {
        let mut text = String::new();
        for key in sent.chars() {
            if key == '<' {
                text.pop();
            } else {
                text.push(key);
            }
        }
        text
    }

    #[test]
    fn an_output_gets_every_step_of_the_plan() {
        let plan = fast("ab{{bold}}c{{hold}}d{{pause 1}}e", &quiet_profile());
        let run = typing_run(&plan);
        let mut output = Recorder::default();
        let reporter = Resumer::default();
        let outcome = type_plan(&run, &plan, &mut output, &reporter);
        assert_eq!(outcome.reason, FinishReason::Completed);
        assert_eq!(output.sent, "ab#cde");
        assert_eq!(*reporter.reasons.lock().unwrap(), ["hold"]);
        assert_eq!(run.delivered.load(Ordering::SeqCst), 5);
    }

    #[test]
    fn typos_are_corrected_through_any_output() {
        for kind in [TypoKind::Neighbor, TypoKind::Swap, TypoKind::Double, TypoKind::Skip] {
            let plan = fast("the quick brown fox", &only_typo(kind));
            let run = typing_run(&plan);
            let mut output = Recorder::default();
            type_plan(&run, &plan, &mut output, &Resumer::default());
            assert!(output.sent.contains('<'));
            assert_eq!(result_of(&output.sent), "the quick brown fox");
        }
    }

    #[test]
    fn an_interrupted_check_pauses_before_the_key_and_loses_nothing() {
        let plan = fast("abc", &quiet_profile());
        let run = typing_run(&plan);
        let mut output = Recorder {
            checks: VecDeque::from([
                Ok(()),
                Err(OutputError::Interrupted("gone".into())),
                Err(OutputError::Interrupted("still gone".into())),
            ]),
            ..Recorder::default()
        };
        let reporter = Resumer::default();
        let outcome = type_plan(&run, &plan, &mut output, &reporter);
        assert_eq!(outcome.reason, FinishReason::Completed);
        assert_eq!(output.sent, "abc");
        assert_eq!(*reporter.reasons.lock().unwrap(), ["gone", "still gone"]);
    }

    #[test]
    fn browser_typos_are_fixed_before_the_word_ends() {
        let mut settings = quiet_profile();
        settings.typos_enabled = true;
        settings.typo_chance = 30.0;
        settings.late_notice_chance = 60.0;
        let steps = script::parse(&"mornings, she (wrote) it down. ".repeat(60), true);
        let crossings = |fix_within_word| {
            let plan = build_plan(&steps, &settings, fix_within_word, Some(9));
            let typos: Vec<_> = plan.entries.iter().filter_map(|e| e.typo.as_ref()).collect();
            assert!(typos.iter().any(|typo| typo.keys.len() > 2));
            typos
                .iter()
                .filter(|typo| typo.keys.iter().any(|key| !key.is_alphabetic()))
                .count()
        };
        assert_eq!(crossings(true), 0);
        // Typing into the active window is as it was.
        assert!(crossings(false) > 0);
    }

    #[test]
    fn a_key_that_fails_halfway_is_never_sent_again() {
        let plan = fast("abc", &quiet_profile());
        let run = typing_run(&plan);
        let mut output = Recorder {
            fail_send: Some((1, OutputError::Interrupted("dropped".into()))),
            ..Recorder::default()
        };
        let reporter = Resumer::default();
        type_plan(&run, &plan, &mut output, &reporter);
        assert_eq!(output.sent, "abc");
        assert_eq!(reporter.reasons.lock().unwrap().len(), 1);
    }

    #[test]
    fn stopping_after_an_interruption_carries_on_after_the_uncertain_key() {
        let plan = fast("abc", &quiet_profile());
        let run = typing_run(&plan);
        let mut output = Recorder {
            fail_send: Some((1, OutputError::Interrupted("dropped".into()))),
            ..Recorder::default()
        };
        let reporter = Resumer {
            stop_instead: true,
            ..Resumer::default()
        };
        let outcome = type_plan(&run, &plan, &mut output, &reporter);
        assert_eq!(outcome.reason, FinishReason::Stopped);
        assert_eq!(output.sent, "ab");
        assert_eq!(run.typed.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn lost_focus_and_failures_still_end_the_session() {
        let plan = fast("abc", &quiet_profile());
        for (error, reason) in [
            (OutputError::FocusLost, FinishReason::FocusLost),
            (OutputError::Failed("blocked".into()), FinishReason::Error),
        ] {
            let run = typing_run(&plan);
            let mut output = Recorder {
                checks: VecDeque::from([Ok(()), Err(error)]),
                ..Recorder::default()
            };
            let outcome = type_plan(&run, &plan, &mut output, &Resumer::default());
            assert_eq!(outcome.reason, reason);
            assert_eq!(output.sent, "a");
        }
    }

    #[test]
    fn the_pacer_makes_up_time_without_bursting() {
        let mut pacer = Pacer::new(true);
        pacer.owe(10.0);
        assert_eq!(pacer.shorten(100.0), 90.0);
        assert_eq!(pacer.shorten(100.0), 100.0);
        // A long hiccup is mostly forgiven, and never halves a delay twice over.
        pacer.owe(5_000.0);
        assert_eq!(pacer.shorten(40.0), 20.0);
        assert_eq!(pacer.shorten(100.0), 60.0);
        assert_eq!(pacer.shorten(100.0), 100.0);
    }

    #[test]
    fn a_slow_output_still_finishes_on_time() {
        struct Slow;
        impl Output for Slow {
            fn check(&mut self) -> Result<(), OutputError> {
                thread::sleep(Duration::from_millis(5));
                Ok(())
            }
            fn send_char(&mut self, _: char) -> Result<(), OutputError> {
                thread::sleep(Duration::from_millis(5));
                Ok(())
            }
            fn send_backspace(&mut self) -> Result<(), OutputError> {
                Ok(())
            }
            fn send_combo(&mut self, _: &KeyCombo) -> Result<(), OutputError> {
                Ok(())
            }
            fn compensates(&self) -> bool {
                true
            }
        }
        let mut plan = fast(&"a".repeat(25), &quiet_profile());
        plan.entries.iter_mut().for_each(|entry| entry.pre_delay_ms = 60.0);
        let run = typing_run(&plan);
        let outcome = type_plan(&run, &plan, &mut Slow, &Resumer::default());
        // 25 × 60 ms = 1.5 s; without making up time it would be over 1.75 s.
        assert!((1_440..1_640).contains(&outcome.elapsed_ms), "{}", outcome.elapsed_ms);
    }

    fn quiet_profile() -> TypingSettings {
        TypingSettings {
            min_wpm: 60.0,
            max_wpm: 120.0,
            randomness: 100.0,
            punctuation_enabled: false,
            line_break_enabled: false,
            thinking_enabled: false,
            burst_enabled: false,
            typos_enabled: false,
            fatigue_enabled: false,
            paragraph_enabled: false,
            word_pause_enabled: false,
            capital_enabled: false,
            warmup_enabled: false,
            ..TypingSettings::default()
        }
    }

    fn build(text: &str, settings: &TypingSettings, seed: u64) -> TypingPlan {
        build_plan(&script::parse(text, true), settings, false, Some(seed))
    }

    fn only_typo(kind: TypoKind) -> TypingSettings {
        TypingSettings {
            typos_enabled: true,
            typo_chance: 100.0,
            typo_neighbor: kind == TypoKind::Neighbor,
            typo_swap: kind == TypoKind::Swap,
            typo_double: kind == TypoKind::Double,
            typo_skip: kind == TypoKind::Skip,
            late_notice_chance: 0.0,
            ..quiet_profile()
        }
    }

    fn pre_delays(plan: &TypingPlan) -> Vec<f64> {
        plan.entries.iter().map(|entry| entry.pre_delay_ms).collect()
    }

    fn mean(values: &[f64]) -> f64 {
        values.iter().sum::<f64>() / values.len() as f64
    }

    fn standard_deviation(values: &[f64]) -> f64 {
        let average = mean(values);
        let variance =
            values.iter().map(|value| (value - average).powi(2)).sum::<f64>() / values.len() as f64;
        variance.sqrt()
    }

    #[test]
    fn keystroke_delays_stay_inside_the_wpm_envelope() {
        let settings = quiet_profile();
        let plan = build(&"a".repeat(600), &settings, 7);
        let fastest = 12_000.0 / settings.max_wpm;
        let slowest = 12_000.0 / settings.min_wpm;
        let delays = pre_delays(&plan);

        for delay in &delays {
            assert!(
                *delay >= fastest - 0.001 && *delay <= slowest + 0.001,
                "delay {delay} escaped the {fastest}..={slowest}ms envelope"
            );
        }
        assert!(
            delays.iter().any(|delay| (delay - fastest).abs() < 5.0)
                && delays.iter().any(|delay| (delay - slowest).abs() < 5.0),
            "the distribution should use both edges of the envelope"
        );
    }

    #[test]
    fn zero_randomness_produces_a_steady_cadence() {
        let settings = TypingSettings {
            randomness: 0.0,
            ..quiet_profile()
        };
        let plan = build(&"a".repeat(80), &settings, 42);
        let delays = pre_delays(&plan);
        let expected = (12_000.0 / settings.min_wpm + 12_000.0 / settings.max_wpm) / 2.0;

        for delay in delays {
            assert!((delay - expected).abs() < 0.0001);
        }
    }

    #[test]
    fn more_randomness_creates_more_variance() {
        let steady = TypingSettings {
            randomness: 12.0,
            ..quiet_profile()
        };
        let lively = TypingSettings {
            randomness: 100.0,
            ..quiet_profile()
        };
        let steady_plan = build(&"a".repeat(500), &steady, 99);
        let lively_plan = build(&"a".repeat(500), &lively, 99);

        let steady_spread = standard_deviation(&pre_delays(&steady_plan));
        let lively_spread = standard_deviation(&pre_delays(&lively_plan));
        assert!(
            lively_spread > steady_spread * 2.5,
            "expected lively spread {lively_spread} to clearly exceed steady spread {steady_spread}"
        );
    }

    #[test]
    fn punctuation_and_line_breaks_add_human_pauses() {
        let settings = TypingSettings {
            randomness: 0.0,
            punctuation_enabled: true,
            punctuation_factor: 3.5,
            line_break_enabled: true,
            line_break_extra_ms: 500,
            ..quiet_profile()
        };
        let plan = build("Wait.\nReally?", &settings, 5);
        let punctuation_pause = plan.entries[4].post_delay_ms;
        let line_break_pause = plan.entries[5].post_delay_ms;
        let plain_pause = plan.entries[1].post_delay_ms;

        assert!(punctuation_pause > 0.0);
        assert!(line_break_pause >= 500.0);
        assert!(plain_pause == 0.0);
    }

    #[test]
    fn typo_probability_and_qwerty_neighbors_are_sound() {
        let settings = only_typo(TypoKind::Neighbor);
        let plan = build(&"a".repeat(400), &settings, 1234);
        let reaction = settings.typo_reaction_ms as f64;
        let backspace = settings.backspace_ms as f64;
        for entry in &plan.entries {
            let typo = entry.typo.as_ref().expect("every letter should typo");
            assert_eq!(typo.keys.len(), 1);
            assert_ne!(typo.keys[0], 'a');
            assert!(qwerty_neighbors('a').unwrap().contains(&typo.keys[0]));
            assert!((reaction * 0.6..=reaction * 1.4).contains(&typo.reaction_ms));
            assert!((backspace * 0.75..=backspace * 1.25).contains(&typo.backspace_ms));
        }

        let uppercase = build("AAA", &settings, 9);
        assert!(uppercase
            .entries
            .iter()
            .all(|entry| entry.typo.as_ref().unwrap().keys[0].is_ascii_uppercase()));

        let punctuation = build("...!?", &settings, 9);
        assert!(punctuation.entries.iter().all(|entry| entry.typo.is_none()));
    }

    #[test]
    fn each_typo_kind_types_the_expected_slip() {
        let first_typo = |kind: TypoKind| {
            let plan = build("ab", &only_typo(kind), 4);
            plan.entries[0].typo.clone().expect("the first letter should typo").keys
        };
        assert_eq!(first_typo(TypoKind::Swap), vec!['b', 'a']);
        assert_eq!(first_typo(TypoKind::Double), vec!['a', 'a']);
        assert_eq!(first_typo(TypoKind::Skip), vec!['b']);

        // Swaps and skips need a following letter; the last one can't do either.
        let swap_only = build("ab", &only_typo(TypoKind::Swap), 4);
        assert!(swap_only.entries[1].typo.is_none());
    }

    #[test]
    fn a_late_noticed_typo_also_erases_the_keys_typed_after_it() {
        let settings = TypingSettings {
            late_notice_chance: 100.0,
            ..only_typo(TypoKind::Neighbor)
        };
        let plan = build("abcdef", &settings, 21);
        let typo = plan.entries[0].typo.as_ref().unwrap();
        assert!((2..=4).contains(&typo.keys.len()));
        assert_eq!(&typo.keys[1..], &['b', 'c', 'd'][..typo.keys.len() - 1]);
        assert_eq!(typo.gaps_ms.len(), typo.keys.len() - 1);

        // Never past the end of a line.
        let short = build("a\nbcd", &settings, 21);
        assert_eq!(short.entries[0].typo.as_ref().unwrap().keys.len(), 1);
    }

    #[test]
    fn commands_become_shortcuts_and_pauses_without_typos() {
        let settings = TypingSettings {
            typos_enabled: true,
            typo_chance: 100.0,
            ..quiet_profile()
        };
        let plan = build("a{{bold}}b{{pause 2}}", &settings, 6);
        let ends: Vec<usize> = plan.entries.iter().map(|entry| entry.source_end).collect();
        assert_eq!(ends, vec![1, 9, 10, 21]);
        assert!(matches!(plan.entries[1].action, Action::Combo(_)));
        assert!(plan.entries[1].typo.is_none());
        assert_eq!(plan.entries[3].action, Action::Pause(2000));
        assert_eq!(plan.entries[3].pre_delay_ms, 2000.0);
    }

    #[test]
    fn a_hold_adds_no_planned_time() {
        let settings = quiet_profile();
        let with_hold = build("ab{{hold}}cd", &settings, 11);
        assert_eq!(with_hold.entries[2].action, Action::Hold);
        assert_eq!(with_hold.entries[2].pre_delay_ms, 0.0);
        assert_eq!(with_hold.entries[2].post_delay_ms, 0.0);
        assert_eq!(with_hold.entries[2].source_end, 10);
    }

    #[test]
    fn paragraphs_capitals_and_words_add_their_own_pauses() {
        let settings = TypingSettings {
            randomness: 0.0,
            paragraph_enabled: true,
            paragraph_extra_ms: 1000,
            capital_enabled: true,
            capital_extra_ms: 100,
            word_pause_enabled: true,
            word_pause_ms: 100,
            ..quiet_profile()
        };
        let plan = build("a b\n\nCd", &settings, 2);
        let base = (12_000.0 / settings.min_wpm + 12_000.0 / settings.max_wpm) / 2.0;
        assert!(plan.entries[1].post_delay_ms >= 40.0, "space");
        assert_eq!(plan.entries[3].post_delay_ms, 0.0, "a single line break");
        assert!(plan.entries[4].post_delay_ms >= 1000.0, "the blank line");
        assert!(plan.entries[5].pre_delay_ms >= base + 60.0, "the capital");
        assert!((plan.entries[6].pre_delay_ms - base).abs() < 0.001, "lowercase");
    }

    #[test]
    fn warm_up_starts_slow_and_reaches_full_speed() {
        let settings = TypingSettings {
            randomness: 0.0,
            warmup_enabled: true,
            warmup_chars: 50,
            ..quiet_profile()
        };
        let plan = build(&"a".repeat(80), &settings, 3);
        let base = (12_000.0 / settings.min_wpm + 12_000.0 / settings.max_wpm) / 2.0;
        assert!((plan.entries[0].pre_delay_ms - base * (1.0 + WARMUP_SLOWDOWN)).abs() < 0.001);
        assert!(plan.entries[25].pre_delay_ms < plan.entries[0].pre_delay_ms);
        assert!((plan.entries[60].pre_delay_ms - base).abs() < 0.001);
    }

    #[test]
    fn disabling_typos_produces_none() {
        let settings = TypingSettings {
            typos_enabled: false,
            typo_chance: 100.0,
            ..quiet_profile()
        };
        let plan = build("Hello, world!", &settings, 8);
        assert!(plan.entries.iter().all(|entry| entry.typo.is_none()));
    }

    #[test]
    fn plan_accounts_for_extra_pauses_in_eta() {
        let settings = TypingSettings {
            randomness: 0.0,
            punctuation_enabled: true,
            punctuation_factor: 4.0,
            ..quiet_profile()
        };
        let plan = build("hi. there.", &settings, 3);
        assert!(plan.total_ms > 0.0);
        assert!(plan.completed_ms.windows(2).all(|window| window[0] <= window[1]));
        assert!((plan.completed_ms.last().unwrap() - plan.total_ms).abs() < 0.0001);
    }

    #[test]
    fn text_normalization_keeps_unicode_intact() {
        assert_eq!(normalize_text("café\r\n世界\r👋"), "café\n世界\n👋");
        assert_eq!(
            normalize_text("café\r\n世界\r👋").chars().count(),
            "café\n世界\n👋".chars().count()
        );
    }

    #[test]
    fn wpm_is_capped_and_reasonable() {
        assert_eq!(compute_wpm(0, Duration::from_secs(2)), 0.0);
        let measured = compute_wpm(10, Duration::from_secs(12));
        assert!((measured - 10.0).abs() < 0.1);
        assert!(compute_wpm(5000, Duration::from_millis(1)) <= 999.0);
    }

    #[test]
    fn waiting_sleeps_for_the_delay_and_a_stop_ends_it_at_once() {
        let run = Arc::new(RunControl::new(1, 10));
        let started = Instant::now();
        assert!(run.wait(Duration::from_millis(40)));
        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(40), "returned early: {waited:?}");
        assert!(waited < Duration::from_millis(400), "overslept: {waited:?}");

        let stopper = Arc::clone(&run);
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            stopper.request_stop(StopIntent::Escape);
        });
        let started = Instant::now();
        assert!(!run.wait(Duration::from_secs(10)));
        assert!(started.elapsed() < Duration::from_secs(2), "the stop wasn't immediate");
        handle.join().unwrap();
    }

    #[test]
    fn a_pause_freezes_the_wait_until_resume() {
        let run = Arc::new(RunControl::new(1, 10));
        run.phase.store(PHASE_TYPING, Ordering::SeqCst);
        let control = Arc::clone(&run);
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(10));
            assert!(control.pause());
            thread::sleep(Duration::from_millis(150));
            assert!(control.resume());
        });
        let started = Instant::now();
        // 60 ms of waiting, with a 150 ms pause in the middle.
        assert!(run.wait(Duration::from_millis(60)));
        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(200), "the pause didn't hold: {waited:?}");
        handle.join().unwrap();
    }

    #[test]
    fn a_start_point_skips_whole_steps_and_never_splits_a_command() {
        // "ab" + "{{bold}}" (8 characters) + "cd"
        let steps = script::parse("ab{{bold}}cd", true);
        assert_eq!(steps_before(&steps, 0), (0, 0));
        assert_eq!(steps_before(&steps, 2), (2, 2));
        // Inside the command: snaps back to where it starts.
        assert_eq!(steps_before(&steps, 5), (2, 2));
        assert_eq!(steps_before(&steps, 10), (3, 10));
        assert_eq!(steps_before(&steps, 11), (4, 11));
        // Past the end: nothing left to type.
        assert_eq!(steps_before(&steps, 99), (5, 12));
    }
}
