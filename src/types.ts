export type TabId = "type" | "presets" | "settings";
export type Phase = "idle" | "countdown" | "typing" | "paused";
export type ThemeChoice = "system" | "light" | "dark";
/** Where keys go: the focused window, or MrTyper's own browser window. */
export type TypingTarget = "active" | "browser";
export type ResolvedTheme = "light" | "dark";

export interface TypingSettings {
  /** 1–30 seconds */
  startDelaySecs: number;
  /** 10–300 WPM */
  minWpm: number;
  /** 10–300 WPM */
  maxWpm: number;
  /** 0–100 percent */
  randomness: number;
  punctuationEnabled: boolean;
  /** 1.0–4.0 multiplier */
  punctuationFactor: number;
  lineBreakEnabled: boolean;
  /** 80–1500 ms */
  lineBreakExtraMs: number;
  thinkingEnabled: boolean;
  /** 20–400 characters between thinking pauses */
  thinkingEveryChars: number;
  /** 300–5000 ms maximum pause length */
  thinkingPauseMaxMs: number;
  burstEnabled: boolean;
  /** 10–100 percent */
  burstIntensity: number;
  typosEnabled: boolean;
  /** 0.5–15 percent per eligible character */
  typoChance: number;
  fatigueEnabled: boolean;
  /** 0–40 percent slow-down across the text */
  fatigueDrift: number;
  /** Which kinds of typo may happen; at least one stays on. */
  typoNeighbor: boolean;
  typoSwap: boolean;
  typoDouble: boolean;
  typoSkip: boolean;
  /** 0–60 percent of typos noticed one to three keys late */
  lateNoticeChance: number;
  /** 40–1500 ms between a typo and the first backspace */
  typoReactionMs: number;
  /** 30–400 ms per backspace */
  backspaceMs: number;
  paragraphEnabled: boolean;
  /** 100–6000 ms extra at a blank line */
  paragraphExtraMs: number;
  wordPauseEnabled: boolean;
  /** 5–500 ms average extra after each space */
  wordPauseMs: number;
  capitalEnabled: boolean;
  /** 5–400 ms average extra before a capital letter */
  capitalExtraMs: number;
  warmupEnabled: boolean;
  /** 20–1000 characters to reach full speed */
  warmupChars: number;
}

export interface AppSettings {
  typing: TypingSettings;
  theme: ThemeChoice;
  alwaysOnTop: boolean;
  stopOnEsc: boolean;
  stopOnFocusLoss: boolean;
  hotkeyStart: string;
  hotkeyPause: string;
  /** Run {{…}} commands in scripts instead of typing them. */
  scriptCommands: boolean;
  /** Look for a new version when MrTyper opens. */
  checkUpdates: boolean;
  /** Show the floating mini window while a session runs. */
  miniWindow: boolean;
  typingTarget: TypingTarget;
}

export interface Preset {
  id: string;
  name: string;
  typing: TypingSettings;
  updatedAt: number;
}

export interface WindowBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BootstrapPayload {
  settings: AppSettings;
  presets: Preset[];
  lastText: string;
  windowBounds: WindowBounds | null;
}

export interface StartRequest {
  text: string;
  settings: AppSettings;
  /** Script position, in code points, to start typing from. 0 is the top. */
  startAt?: number;
}

export interface EngineStatus {
  phase: Phase;
  runId: number | null;
  countdown: number | null;
  typed: number;
  total: number;
  wpm: number;
  etaSecs: number | null;
  elapsedMs: number;
}

export interface PhasePayload {
  phase: Phase;
  runId: number;
  countdown: number | null;
  total: number;
  /** The pause came from a {{hold}} command in the script. */
  held?: boolean;
  /** Why the session paused by itself: the browser stopped taking keys. */
  notice?: string | null;
}

export interface ProgressPayload {
  runId: number;
  typed: number;
  total: number;
  wpm: number;
  etaSecs: number | null;
  elapsedMs: number;
}

export interface KeystrokePayload {
  runId: number;
  index: number;
  kind: "key" | "typo" | "correction";
}

export type FinishReason =
  | "completed"
  | "stopped"
  | "escape"
  | "focusLost"
  | "error";

export interface FinishedPayload {
  runId: number;
  reason: FinishReason;
  typed: number;
  total: number;
  elapsedMs: number;
  wpm: number;
  message?: string | null;
}

export interface ToastPayload {
  kind: "info" | "success" | "warning" | "error";
  title?: string;
  message: string;
}

export interface BrowserStatus {
  state: "notInstalled" | "closed" | "starting" | "signingIn" | "connected";
  /** Title of the tab a session would type into. */
  tab: string | null;
  /** That tab has a text cursor. */
  ready: boolean;
  /** Why the browser isn't open, when that wasn't asked for. */
  message: string | null;
}

export interface BackendEvents {
  "browser-status": BrowserStatus;
  "typing-phase": PhasePayload;
  "typing-progress": ProgressPayload;
  "typing-keystroke": KeystrokePayload;
  "typing-finished": FinishedPayload;
  "mrtyper-toast": ToastPayload;
}

export interface ToastMessage {
  id: number;
  kind: ToastPayload["kind"];
  title?: string;
  message: string;
}

export interface SessionSummary {
  reason: FinishReason;
  typed: number;
  total: number;
  elapsedMs: number;
  wpm: number;
  message?: string | null;
}

export interface LiveEngineState {
  phase: Phase;
  /** Paused by a {{hold}} command, waiting for the user to resume. */
  held: boolean;
  /** Why the session paused by itself, or null. */
  notice: string | null;
  countdown: number | null;
  typed: number;
  total: number;
  wpm: number;
  etaSecs: number | null;
  elapsedMs: number;
  runId: number | null;
}
