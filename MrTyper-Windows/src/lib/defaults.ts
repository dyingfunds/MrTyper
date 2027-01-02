import { PLATFORM } from "./platform";
import type { AppSettings, Preset, TypingSettings } from "../types";

export const DEFAULT_TYPING: TypingSettings = {
  startDelaySecs: 5,
  minWpm: 55,
  maxWpm: 105,
  randomness: 62,
  punctuationEnabled: true,
  punctuationFactor: 2.4,
  lineBreakEnabled: true,
  lineBreakExtraMs: 380,
  thinkingEnabled: true,
  thinkingEveryChars: 95,
  thinkingPauseMaxMs: 1400,
  burstEnabled: true,
  burstIntensity: 38,
  typosEnabled: true,
  typoChance: 2.5,
  fatigueEnabled: false,
  fatigueDrift: 18,
  typoNeighbor: true,
  typoSwap: true,
  typoDouble: true,
  typoSkip: true,
  lateNoticeChance: 20,
  typoReactionMs: 140,
  backspaceMs: 80,
  paragraphEnabled: true,
  paragraphExtraMs: 1100,
  wordPauseEnabled: false,
  wordPauseMs: 60,
  capitalEnabled: true,
  capitalExtraMs: 60,
  warmupEnabled: false,
  warmupChars: 160,
};

export const DEFAULT_SETTINGS: AppSettings = {
  typing: DEFAULT_TYPING,
  theme: "system",
  alwaysOnTop: false,
  stopOnEsc: true,
  stopOnFocusLoss: true,
  hotkeyStart: "F8",
  hotkeyPause: "F9",
  scriptCommands: true,
  checkUpdates: true,
  miniWindow: true,
  typingTarget: "active",
};

export const PRESET_BLUEPRINTS: Array<{
  name: string;
  typing: Partial<TypingSettings>;
}> = [
  {
    name: "Fast & clean",
    typing: {
      startDelaySecs: 3,
      minWpm: 150,
      maxWpm: 210,
      randomness: 42,
      punctuationEnabled: true,
      punctuationFactor: 1.6,
      lineBreakEnabled: true,
      lineBreakExtraMs: 180,
      thinkingEnabled: false,
      thinkingEveryChars: 140,
      thinkingPauseMaxMs: 700,
      burstEnabled: true,
      burstIntensity: 28,
      typosEnabled: false,
      typoChance: 0.5,
      fatigueEnabled: false,
      fatigueDrift: 8,
    },
  },
  {
    name: "Careful",
    typing: {
      startDelaySecs: 7,
      minWpm: 45,
      maxWpm: 72,
      randomness: 54,
      punctuationEnabled: true,
      punctuationFactor: 3.2,
      lineBreakEnabled: true,
      lineBreakExtraMs: 680,
      thinkingEnabled: true,
      thinkingEveryChars: 62,
      thinkingPauseMaxMs: 2400,
      burstEnabled: false,
      burstIntensity: 22,
      typosEnabled: false,
      typoChance: 0.5,
      fatigueEnabled: true,
      fatigueDrift: 12,
    },
  },
  {
    name: "Sloppy",
    typing: {
      startDelaySecs: 5,
      minWpm: 62,
      maxWpm: 98,
      randomness: 92,
      punctuationEnabled: true,
      punctuationFactor: 2.1,
      lineBreakEnabled: true,
      lineBreakExtraMs: 320,
      thinkingEnabled: true,
      thinkingEveryChars: 54,
      thinkingPauseMaxMs: 960,
      burstEnabled: true,
      burstIntensity: 58,
      typosEnabled: true,
      typoChance: 8.5,
      fatigueEnabled: true,
      fatigueDrift: 24,
    },
  },
  {
    name: "Slow & realistic",
    typing: {
      startDelaySecs: 6,
      minWpm: 30,
      maxWpm: 48,
      randomness: 70,
      punctuationFactor: 3,
      lineBreakExtraMs: 820,
      thinkingEnabled: true,
      thinkingEveryChars: 48,
      thinkingPauseMaxMs: 3200,
      burstEnabled: true,
      burstIntensity: 22,
      typosEnabled: true,
      typoChance: 2.5,
      fatigueEnabled: true,
      fatigueDrift: 16,
      lateNoticeChance: 25,
      typoReactionMs: 280,
      backspaceMs: 130,
      paragraphExtraMs: 2400,
      wordPauseEnabled: true,
      wordPauseMs: 90,
      capitalExtraMs: 110,
      warmupEnabled: true,
      warmupChars: 220,
    },
  },
  {
    name: "Hunt & peck",
    typing: {
      startDelaySecs: 6,
      minWpm: 16,
      maxWpm: 30,
      randomness: 85,
      punctuationFactor: 3.4,
      lineBreakExtraMs: 1100,
      thinkingEnabled: true,
      thinkingEveryChars: 36,
      thinkingPauseMaxMs: 2600,
      burstEnabled: false,
      burstIntensity: 10,
      typosEnabled: true,
      typoChance: 4,
      fatigueEnabled: false,
      lateNoticeChance: 10,
      typoReactionMs: 420,
      backspaceMs: 180,
      paragraphExtraMs: 2000,
      wordPauseEnabled: true,
      wordPauseMs: 160,
      capitalExtraMs: 200,
    },
  },
  {
    name: "Typo storm",
    typing: {
      startDelaySecs: 5,
      minWpm: 60,
      maxWpm: 95,
      randomness: 80,
      punctuationFactor: 2,
      lineBreakExtraMs: 300,
      thinkingEnabled: true,
      thinkingEveryChars: 80,
      thinkingPauseMaxMs: 1200,
      burstEnabled: true,
      burstIntensity: 60,
      typosEnabled: true,
      typoChance: 15,
      fatigueEnabled: false,
      lateNoticeChance: 45,
      typoReactionMs: 160,
      backspaceMs: 70,
    },
  },
  {
    name: "Tired, late night",
    typing: {
      startDelaySecs: 6,
      minWpm: 34,
      maxWpm: 64,
      randomness: 78,
      punctuationFactor: 2.8,
      lineBreakExtraMs: 700,
      thinkingEnabled: true,
      thinkingEveryChars: 44,
      thinkingPauseMaxMs: 4000,
      burstEnabled: true,
      burstIntensity: 30,
      typosEnabled: true,
      typoChance: 7,
      fatigueEnabled: true,
      fatigueDrift: 40,
      lateNoticeChance: 35,
      typoReactionMs: 340,
      backspaceMs: 110,
      paragraphExtraMs: 2800,
      wordPauseEnabled: true,
      wordPauseMs: 70,
    },
  },
];

export function makeDefaultPresets(now = Date.now()): Preset[] {
  return PRESET_BLUEPRINTS.map((blueprint, index) => ({
    id: `starter-${index + 1}`,
    name: blueprint.name,
    typing: { ...DEFAULT_TYPING, ...blueprint.typing },
    updatedAt: now - (PRESET_BLUEPRINTS.length - index) * 86_400_000,
  }));
}

/** Coerce persisted or imported settings into a safe, complete shape. */
export function normalizeTyping(value: Partial<TypingSettings> | undefined): TypingSettings {
  const merged = { ...DEFAULT_TYPING, ...value };
  const minWpm = clamp(round(merged.minWpm), 10, 300);
  const maxWpm = clamp(round(merged.maxWpm), minWpm, 300);
  const pauseMin = clamp(round(merged.thinkingPauseMaxMs), 300, 5000);

  return {
    ...merged,
    startDelaySecs: clamp(round(merged.startDelaySecs), 1, 30),
    minWpm,
    maxWpm,
    randomness: clamp(round(merged.randomness), 0, 100),
    punctuationFactor: clamp(round1(merged.punctuationFactor), 1, 4),
    lineBreakExtraMs: clamp(round(merged.lineBreakExtraMs), 80, 1500),
    thinkingEveryChars: clamp(round(merged.thinkingEveryChars), 20, 400),
    thinkingPauseMaxMs: pauseMin,
    burstIntensity: clamp(round(merged.burstIntensity), 10, 100),
    typoChance: clamp(round1(merged.typoChance), 0.5, 15),
    fatigueDrift: clamp(round(merged.fatigueDrift), 0, 40),
    punctuationEnabled: Boolean(merged.punctuationEnabled),
    lineBreakEnabled: Boolean(merged.lineBreakEnabled),
    thinkingEnabled: Boolean(merged.thinkingEnabled),
    burstEnabled: Boolean(merged.burstEnabled),
    typosEnabled: Boolean(merged.typosEnabled),
    fatigueEnabled: Boolean(merged.fatigueEnabled),
    ...typoKinds(merged),
    lateNoticeChance: clamp(round(merged.lateNoticeChance), 0, 60),
    typoReactionMs: clamp(round(merged.typoReactionMs), 40, 1500),
    backspaceMs: clamp(round(merged.backspaceMs), 30, 400),
    paragraphEnabled: Boolean(merged.paragraphEnabled),
    paragraphExtraMs: clamp(round(merged.paragraphExtraMs), 100, 6000),
    wordPauseEnabled: Boolean(merged.wordPauseEnabled),
    wordPauseMs: clamp(round(merged.wordPauseMs), 5, 500),
    capitalEnabled: Boolean(merged.capitalEnabled),
    capitalExtraMs: clamp(round(merged.capitalExtraMs), 5, 400),
    warmupEnabled: Boolean(merged.warmupEnabled),
    warmupChars: clamp(round(merged.warmupChars), 20, 1000),
  };
}

/** At least one kind of typo stays on, as in the engine. */
function typoKinds(typing: TypingSettings) {
  const kinds = {
    typoNeighbor: Boolean(typing.typoNeighbor),
    typoSwap: Boolean(typing.typoSwap),
    typoDouble: Boolean(typing.typoDouble),
    typoSkip: Boolean(typing.typoSkip),
  };
  if (!kinds.typoNeighbor && !kinds.typoSwap && !kinds.typoDouble && !kinds.typoSkip) {
    kinds.typoNeighbor = true;
  }
  return kinds;
}

export function normalizeSettings(value: Partial<AppSettings> | undefined): AppSettings {
  const merged = { ...DEFAULT_SETTINGS, ...value };
  const theme =
    merged.theme === "light" || merged.theme === "dark" || merged.theme === "system"
      ? merged.theme
      : "system";

  return {
    typing: normalizeTyping(merged.typing),
    theme,
    alwaysOnTop: Boolean(merged.alwaysOnTop),
    stopOnEsc: Boolean(merged.stopOnEsc),
    stopOnFocusLoss: Boolean(merged.stopOnFocusLoss),
    hotkeyStart: validHotkey(merged.hotkeyStart) ? merged.hotkeyStart : "F8",
    hotkeyPause: validHotkey(merged.hotkeyPause) ? merged.hotkeyPause : "F9",
    scriptCommands: Boolean(merged.scriptCommands),
    checkUpdates: Boolean(merged.checkUpdates),
    miniWindow: Boolean(merged.miniWindow),
    typingTarget:
      merged.typingTarget === "browser" && PLATFORM.browserTarget ? "browser" : "active",
  };
}

export function validHotkey(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value.trim().length > 0 &&
    !value.toUpperCase().startsWith("ESCAPE")
  );
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Number.isFinite(value) ? value : min));
}

function round(value: number): number {
  return Math.round(value);
}

function round1(value: number): number {
  return Math.round(value * 10) / 10;
}
