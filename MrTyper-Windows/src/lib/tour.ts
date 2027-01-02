/**
 * The first-run walkthrough: its steps, and whether it has been seen.
 *
 * Steps point at real controls through `data-tour` attributes, so moving a
 * control keeps its step working. "Seen" lives in webview storage beside the
 * UI prefs, not in the native settings file.
 */
import { PLATFORM } from "./platform";
import { STORAGE_KEY as UI_PREFS_KEY } from "./uiPrefs";
import { formatHotkey } from "./utils";
import type { TabId } from "../types";

const TOUR_KEY = "mrtyper.tour.v1";

/**
 * Read once, when the module loads and before App first saves its UI prefs.
 * A fresh install has neither key. An install from before the tour existed
 * already has UI prefs, so it isn't shown the tour on update.
 */
const launchState: "fresh" | "seen" | "existing" = (() => {
  try {
    if (window.localStorage.getItem(TOUR_KEY)) return "seen";
    return window.localStorage.getItem(UI_PREFS_KEY) ? "existing" : "fresh";
  } catch {
    return "seen";
  }
})();

/** True when this launch is the first one after installing. */
export function isFirstLaunch(): boolean {
  return launchState === "fresh";
}

/** Remembers that the tour was finished, skipped or isn't needed. */
export function markTourSeen(): void {
  try {
    window.localStorage.setItem(TOUR_KEY, "seen");
  } catch {
    // Best effort: at worst the tour shows again next launch.
  }
}

/** Existing installs record that they skip the tour, once. */
export function recordExistingInstall(): void {
  if (launchState === "existing") markTourSeen();
}

export interface TourContext {
  hotkeyStart: string;
  hotkeyPause: string;
  startDelaySecs: number;
  stopOnEsc: boolean;
}

export interface TourStep {
  id: string;
  /** The `data-tour` value of the element to spotlight; none centres the card. */
  target?: string;
  /** The page the target lives on. */
  tab?: TabId;
  kicker: string;
  title: string;
  body: (context: TourContext) => string;
  /** Optional short tip under the body. */
  tip?: (context: TourContext) => string;
}

export const TOUR_STEPS: TourStep[] = [
  {
    id: "welcome",
    tab: "type",
    kicker: "Welcome",
    title: "Meet MrTyper",
    body: () =>
      "MrTyper types your text into any window, one real keystroke at a time, at a human pace: a natural rhythm, pauses to think, and the odd typo it goes back and fixes. This short tour shows you the basics.",
    tip: () =>
      "Use the arrow keys or the buttons to move. Esc skips the tour; you can take it again any time.",
  },
  {
    id: "script",
    target: "script",
    tab: "type",
    kicker: "Your script",
    title: "Put your text here",
    body: () =>
      "Whatever MrTyper should type goes in this panel. Paste it, write it, or drag a .txt, .md or .docx file onto it. The counter at the top shows the characters, the words and roughly how long typing will take at your current speed.",
    tip: () => "Your script is saved automatically, so it's still here next time.",
  },
  {
    id: "script-tools",
    target: "script-tools",
    tab: "type",
    kicker: "Your script",
    title: "Script tools",
    body: () =>
      "From left to right: open a file, insert a formatting command, paste from the clipboard and clear the script. Commands such as {{bold}} or {{pause 3}} aren't typed out. MrTyper presses the matching Google Docs shortcut, or waits, so formatting comes out right.",
    tip: () =>
      "Commands show as chips in the script. Opening a Word file turns its headings, bold and lists into commands for you.",
  },
  {
    id: "tempo",
    target: "tempo",
    tab: "type",
    kicker: "Rhythm",
    title: "Set the tempo",
    body: () =>
      "Pick the slowest and fastest speed in words per minute. MrTyper wanders between the two like a real typist instead of holding one robotic speed. Need it done by a certain time? Enter the minutes under Finish in and press Fit to set the tempo for you.",
    tip: () =>
      "Below the dial, Head start is how long you get before the first key, and Randomness sets how uneven the keystrokes are.",
  },
  {
    id: "humanize",
    target: "humanize",
    tab: "type",
    kicker: "Rhythm",
    title: "Make it human",
    body: () =>
      "Each key switches on a human habit: pausing at punctuation and new lines, stopping to think, typing in bursts, making typos and correcting them, and slowing down with fatigue. The meter shows how natural the result will look.",
    tip: () => "Open Setup to fine-tune each one, such as how often typos happen.",
  },
  {
    id: "start",
    target: "start",
    tab: "type",
    kicker: "Typing",
    title: "Start typing",
    body: ({ hotkeyStart, startDelaySecs }) =>
      `Press Start, or ${formatHotkey(hotkeyStart)} from any window. You then get a ${startDelaySecs}-second head start: click into the place you want the text, such as a Google Doc, and leave the cursor where typing should begin. MrTyper types into whatever window has focus.`,
    tip: () => "MrTyper never types into its own window, so you can't start it by accident.",
  },
  {
    id: "transport",
    target: "transport",
    tab: "type",
    kicker: "Typing",
    title: "While it types",
    body: ({ hotkeyStart, hotkeyPause, stopOnEsc }) =>
      `Press ${formatHotkey(hotkeyPause)} to pause and resume, and ${formatHotkey(hotkeyStart)} or Stop to end the run.${
        stopOnEsc ? " Esc is the emergency stop: it halts every keystroke instantly." : ""
      } This bar shows the live speed, progress and time left, and the scope draws each key, typo and pause as it happens.`,
    tip: () =>
      "If a run stops part way, Start becomes Carry on, so you can pick up exactly where it left off.",
  },
  {
    id: "presets",
    target: "tab-presets",
    tab: "presets",
    kicker: "Presets",
    title: "Save rhythms as presets",
    body: () =>
      "A preset stores your whole typing style: tempo, head start and every humanize setting. Save the current one, then load it in a click, say a careful one for essays and a quick one for notes. A few ready-made styles are included to start from.",
    tip: () => "Presets can be exported to a file and imported on another computer.",
  },
  {
    id: "shortcuts",
    target: "settings-shortcuts",
    tab: "settings",
    kicker: "Setup",
    title: "Shortcuts and settings",
    body: ({ hotkeyStart, hotkeyPause }) =>
      `Setup holds everything else. These global shortcuts, ${formatHotkey(hotkeyStart)} and ${formatHotkey(hotkeyPause)} for now, work while MrTyper is in the background; click one to record a new key. Further down: script commands, the full humanize engine, colours and updates.`,
    tip: () => "Ctrl+1, Ctrl+2 and Ctrl+3 switch between Type, Presets and Setup.",
  },
  {
    id: "safety",
    target: "settings-safety",
    tab: "settings",
    kicker: "Setup",
    title: "Your safety net",
    body: () =>
      "Escape stops typing instantly. Stop when focus leaves halts the run if another window takes focus, so keystrokes never land somewhere you didn't mean. Both are on by default; keep them on while you get used to MrTyper.",
  },
  {
    id: "done",
    target: "tour-button",
    tab: "type",
    kicker: "All set",
    title: "You're ready",
    body: () =>
      "Try a short test first: paste a sentence, press Start, then click into a blank document during the head start and watch it type. Once that works, go for the real thing.",
    tip: () =>
      `Take this tour again any time with this ? button, or from Setup → About. Closing the window hides MrTyper to the ${PLATFORM.hideTarget}, where it keeps running.`,
  },
];
