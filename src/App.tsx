import { AnimatePresence, MotionConfig, motion } from "framer-motion";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { CountdownOverlay } from "./components/CountdownOverlay";
import { Logo } from "./components/Logo";
import { Rail, TAB_ORDER } from "./components/Rail";
import { TitleBar } from "./components/TitleBar";
import { ToastHost } from "./components/ToastHost";
import { Tour } from "./components/Tour";
import { UpdateBanner } from "./components/UpdateBanner";
import {
  bootstrap,
  closeBrowser,
  deletePreset,
  emergencyStop,
  exportPresetsFile,
  friendlyError,
  getBrowserStatus,
  getEngineStatus,
  hideWindow,
  isTauri,
  isWindowMaximized,
  minimizeWindow,
  onBackendEvent,
  onWindowGeometryChange,
  onWindowMaximizeChange,
  openBrowser,
  openBrowserDownload,
  pauseTyping,
  readWindowBounds,
  renamePreset,
  resumeTyping,
  revealFile,
  saveLastText,
  savePreset,
  saveSettings,
  saveWindowBounds,
  setAlwaysOnTop,
  setBackdropTheme,
  showWindow,
  signInBrowser,
  startTyping,
  stopTyping,
  toggleMaximizeWindow,
} from "./lib/bridge";
import {
  DEFAULT_SETTINGS,
  makeDefaultPresets,
  normalizeSettings,
} from "./lib/defaults";
import { celebrate, useKonamiCode } from "./lib/easterEgg";
import { liveBus } from "./lib/liveBus";
import {
  parsePresetFile,
  presetFileContents,
  presetFileName,
  uniquePresetName,
} from "./lib/presetFiles";
import { pageEnter, pageExit, springSoft } from "./lib/motion";
import { isFirstLaunch, markTourSeen, recordExistingInstall } from "./lib/tour";
import {
  REDUCED_MOTION_QUERY,
  applyEditorLook,
  applyReducedMotion,
  loadUiPrefs,
  saveUiPrefs,
  shouldReduceMotion,
  type MotionPref,
  type UiPrefs,
} from "./lib/uiPrefs";
import { applyPalette, paletteColors } from "./lib/palette";
import { PLATFORM } from "./lib/platform";
import {
  INITIAL_UPDATE_STATE,
  checkForUpdate,
  installUpdate,
  openReleasePage,
  type UpdateState,
} from "./lib/updates";
import { characterCount, formatWpm, indexOfCodePoint } from "./lib/utils";
import { PresetsPage } from "./pages/PresetsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { TypePage } from "./pages/TypePage";
import type {
  AppSettings,
  BackendEvents,
  BrowserStatus,
  FinishReason,
  LiveEngineState,
  Preset,
  ProgressPayload,
  ResolvedTheme,
  SessionSummary,
  TabId,
  ToastMessage,
  ToastPayload,
  TypingSettings,
} from "./types";

const EMPTY_ENGINE: LiveEngineState = {
  phase: "idle",
  held: false,
  notice: null,
  countdown: null,
  typed: 0,
  total: 0,
  wpm: 0,
  etaSecs: null,
  elapsedMs: 0,
  runId: null,
};

const CLOSED_BROWSER: BrowserStatus = {
  state: "closed",
  tab: null,
  ready: false,
  message: null,
};

type Notify = (
  kind: ToastPayload["kind"],
  title: string,
  message: string,
) => void;

const FINISH_TITLES: Record<FinishReason, string> = {
  completed: "Delivered",
  stopped: "Session stopped",
  escape: "Emergency stop",
  focusLost: "Focus left the target",
  error: "Typing interrupted",
};

const TOAST_TITLES: Record<ToastPayload["kind"], string> = {
  info: "Heads up",
  success: "Done",
  warning: "A small snag",
  error: "Something went wrong",
};

const BOOT_WORD = "MrTyper";

/** Pages slide along the rail's axis, in the direction you travelled. */
const pageVariants = {
  enter: (direction: number) => ({ opacity: 0, y: direction * 20 }),
  center: { opacity: 1, y: 0, transition: pageEnter },
  exit: (direction: number) => ({
    opacity: 0,
    y: direction * -12,
    transition: pageExit,
  }),
};

function App() {
  const [ready, setReady] = useState(false);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [text, setText] = useState("");
  const [tab, setTabState] = useState<TabId>("type");
  const [direction, setDirection] = useState(1);
  const [engine, setEngine] = useState<LiveEngineState>(EMPTY_ENGINE);
  const [lastRun, setLastRun] = useState<SessionSummary | null>(null);
  /** Where the next run starts, in code points; null starts at the top. */
  const [startAt, setStartAt] = useState<number | null>(null);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [maximized, setMaximized] = useState(false);
  const [uiPrefs, setUiPrefs] = useState<UiPrefs>(loadUiPrefs);
  const [systemReducesMotion, setSystemReducesMotion] = useState(
    () => window.matchMedia(REDUCED_MOTION_QUERY).matches,
  );
  const [systemDark, setSystemDark] = useState(() =>
    window.matchMedia("(prefers-color-scheme: dark)").matches,
  );
  const [update, setUpdate] = useState<UpdateState>(INITIAL_UPDATE_STATE);
  const [updateDismissed, setUpdateDismissed] = useState(false);
  const [tourOpen, setTourOpen] = useState(false);
  const [browser, setBrowser] = useState<BrowserStatus>(CLOSED_BROWSER);

  const skipSettingsSave = useRef(true);
  const skipTextSave = useRef(true);
  const activeRunId = useRef<number | null>(null);
  const toastId = useRef(0);
  const toastTimers = useRef(new Map<number, ReturnType<typeof setTimeout>>());
  const lastToast = useRef<{ signature: string; time: number } | null>(null);
  const pendingProgress = useRef<ProgressPayload | null>(null);
  const progressFrame = useRef(0);
  /** Set when the pending progress commit is a timer (low detail), not a frame. */
  const progressIsTimer = useRef(false);
  const lowDetailRef = useRef(false);
  const enginePhaseRef = useRef(engine.phase);
  const settingsRef = useRef(settings);
  const textRef = useRef(text);
  const tabRef = useRef(tab);
  const presetsRef = useRef(presets);
  const startAtRef = useRef(startAt);

  enginePhaseRef.current = engine.phase;
  settingsRef.current = settings;
  textRef.current = text;
  tabRef.current = tab;
  presetsRef.current = presets;
  startAtRef.current = startAt;

  const resolvedTheme: ResolvedTheme =
    settings.theme === "system" ? (systemDark ? "dark" : "light") : settings.theme;
  const {
    palette,
    customPalettes,
    motion: motionPref,
    editorFont,
    editorSize,
    showScope,
    lowDetailTyping,
  } = uiPrefs;
  const colors = paletteColors(palette, customPalettes);
  const lowDetail =
    lowDetailTyping && (engine.phase === "typing" || engine.phase === "paused");
  lowDetailRef.current = lowDetail;
  const reduceMotion = shouldReduceMotion(motionPref, systemReducesMotion);
  const paletteKey = `${resolvedTheme}:${colors.dark}:${colors.light}:${colors.accent}`;

  const setTab = useCallback((next: TabId) => {
    const from = TAB_ORDER.indexOf(tabRef.current);
    const to = TAB_ORDER.indexOf(next);
    if (from === to) return;
    setDirection(to > from ? 1 : -1);
    setTabState(next);
  }, []);

  /* ---------------------------------------------------------------- */
  /* Toasts                                                            */
  /* ---------------------------------------------------------------- */

  const dismissToast = useCallback((id: number) => {
    const timer = toastTimers.current.get(id);
    if (timer) clearTimeout(timer);
    toastTimers.current.delete(id);
    setToasts((current) => current.filter((toast) => toast.id !== id));
  }, []);

  const notify = useCallback<Notify>((kind, title, message) => {
    const signature = `${kind}:${title}:${message}`;
    const now = Date.now();
    if (
      lastToast.current &&
      lastToast.current.signature === signature &&
      now - lastToast.current.time < 1400
    ) {
      return;
    }
    lastToast.current = { signature, time: now };
    const id = ++toastId.current;
    setToasts((current) => [...current.slice(-2), { id, kind, title, message }]);
    const timer = setTimeout(() => {
      toastTimers.current.delete(id);
      setToasts((current) => current.filter((toast) => toast.id !== id));
    }, 4800);
    toastTimers.current.set(id, timer);
  }, []);

  const notifyBackendToast = useCallback(
    (payload: ToastPayload) => {
      notify(payload.kind, payload.title ?? TOAST_TITLES[payload.kind], payload.message);
    },
    [notify],
  );

  useEffect(() => {
    const timers = toastTimers.current;
    return () => {
      timers.forEach((timer) => clearTimeout(timer));
      timers.clear();
    };
  }, []);

  /* ---------------------------------------------------------------- */
  /* Boot                                                              */
  /* ---------------------------------------------------------------- */

  useEffect(() => {
    let cancelled = false;

    async function load() {
      try {
        const snapshot = await bootstrap();
        if (cancelled) return;
        setSettings(normalizeSettings(snapshot.settings));
        setPresets(snapshot.presets);
        setText(snapshot.lastText);
        try {
          const status = await getEngineStatus();
          if (!cancelled && status.phase !== "idle") {
            activeRunId.current = status.runId;
            setEngine({
              phase: status.phase,
              held: false,
              notice: null,
              countdown: status.countdown,
              typed: status.typed,
              total: status.total,
              wpm: status.wpm,
              etaSecs: status.etaSecs,
              elapsedMs: status.elapsedMs,
              runId: status.runId,
            });
          }
        } catch {
          // A status read is optional; live events will populate the UI.
        }
        if (!cancelled) setReady(true);
      } catch (error) {
        if (cancelled) return;
        setSettings(DEFAULT_SETTINGS);
        setPresets(makeDefaultPresets());
        setReady(true);
        notify("error", "Couldn't load preferences", friendlyError(error));
      }
    }

    void load();
    return () => {
      cancelled = true;
    };
  }, [notify]);

  useEffect(() => {
    if (!ready) return;
    // The window starts hidden on every platform, so this must not wait for an
    // animation frame: a webview may run none while hidden (WebKitGTK doesn't),
    // and the window would then never be shown.
    void showWindow().catch(() => undefined);
  }, [ready]);

  /* ---------------------------------------------------------------- */
  /* Native event stream                                               */
  /* ---------------------------------------------------------------- */

  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];

    function dropPendingProgress() {
      pendingProgress.current = null;
      if (progressFrame.current) {
        if (progressIsTimer.current) window.clearTimeout(progressFrame.current);
        else cancelAnimationFrame(progressFrame.current);
        progressFrame.current = 0;
      }
    }

    // Progress can arrive faster than the display refreshes. Keep only the
    // newest sample and commit it once per frame; a hidden window commits none.
    function flushProgress() {
      progressFrame.current = 0;
      const payload = pendingProgress.current;
      pendingProgress.current = null;
      if (!payload) return;
      setEngine((current) => {
        if (current.runId !== null && current.runId !== payload.runId) return current;
        return {
          ...current,
          runId: payload.runId,
          typed: payload.typed,
          total: payload.total,
          wpm: payload.wpm,
          etaSecs: payload.etaSecs,
          elapsedMs: payload.elapsedMs,
        };
      });
    }

    const handlers: {
      [K in keyof BackendEvents]: (payload: BackendEvents[K]) => void;
    } = {
      "typing-phase": (payload) => {
        if (payload.phase === "idle") {
          activeRunId.current = null;
          dropPendingProgress();
          setEngine((current) =>
            current.phase === "idle"
              ? current
              : { ...current, phase: "idle", held: false, notice: null, countdown: null },
          );
          return;
        }
        // A run can also begin from the global hotkey or the tray, so a new
        // run id always resets the readouts instead of being ignored.
        if (activeRunId.current !== payload.runId) {
          activeRunId.current = payload.runId;
          dropPendingProgress();
          setLastRun(null);
        }
        setEngine((current) => {
          if (current.runId !== null && payload.runId < current.runId) return current;
          const base = current.runId === payload.runId ? current : EMPTY_ENGINE;
          return {
            ...base,
            phase: payload.phase,
            held: payload.phase === "paused" && Boolean(payload.held),
            notice: payload.phase === "paused" ? (payload.notice ?? null) : null,
            countdown: payload.countdown,
            runId: payload.runId,
            total: payload.total,
          };
        });
      },
      "typing-progress": (payload) => {
        if (activeRunId.current !== null && activeRunId.current !== payload.runId) return;
        pendingProgress.current = payload;
        if (!progressFrame.current) {
          // Low detail commits progress four times a second; otherwise once
          // per frame.
          progressIsTimer.current = lowDetailRef.current;
          progressFrame.current = lowDetailRef.current
            ? window.setTimeout(flushProgress, 250)
            : requestAnimationFrame(flushProgress);
        }
      },
      "typing-keystroke": (payload) => {
        if (activeRunId.current !== null && activeRunId.current !== payload.runId) return;
        // Deliberately not React state: see lib/liveBus.
        liveBus.emit(payload.kind);
      },
      "typing-finished": (payload) => {
        if (activeRunId.current !== null && activeRunId.current !== payload.runId) {
          return;
        }
        activeRunId.current = null;
        dropPendingProgress();
        // A run that stopped part way offers to carry on from where it got to.
        setStartAt(
          payload.reason !== "completed" && payload.typed > 0 && payload.typed < payload.total
            ? payload.typed
            : null,
        );
        setLastRun({
          reason: payload.reason,
          typed: payload.typed,
          total: payload.total,
          elapsedMs: payload.elapsedMs,
          wpm: payload.wpm,
          message: payload.message,
        });
        setEngine((current) => ({
          ...current,
          phase: "idle",
          held: false,
          notice: null,
          countdown: null,
          runId: payload.runId,
          typed: payload.typed,
          total: payload.total,
          wpm: payload.wpm,
          elapsedMs: payload.elapsedMs,
          etaSecs: 0,
        }));

        switch (payload.reason) {
          case "completed":
            notify(
              "success",
              FINISH_TITLES.completed,
              `${payload.typed.toLocaleString()} characters delivered${
                payload.wpm > 0 ? ` at ${formatWpm(payload.wpm)} WPM` : ""
              }.`,
            );
            break;
          case "escape":
            notify("warning", FINISH_TITLES.escape, "All keystrokes were killed instantly.");
            break;
          case "focusLost":
            notify(
              "warning",
              FINISH_TITLES.focusLost,
              "MrTyper stopped because another window took focus.",
            );
            break;
          case "stopped":
            notify(
              payload.typed > 0 ? "info" : "warning",
              FINISH_TITLES.stopped,
              payload.typed > 0
                ? `${payload.typed.toLocaleString()} characters were delivered.`
                : "No keystrokes were sent.",
            );
            break;
          default:
            notify(
              "error",
              FINISH_TITLES.error,
              payload.message ?? "MrTyper stopped before finishing.",
            );
        }
      },
      "browser-status": (payload) => setBrowser(payload),
      "mrtyper-toast": notifyBackendToast,
    };

    async function subscribe() {
      try {
        const unsubscribers = await Promise.all(
          (Object.keys(handlers) as Array<keyof BackendEvents>).map((event) =>
            onBackendEvent(event, handlers[event] as never),
          ),
        );
        if (cancelled) {
          unsubscribers.forEach((unsubscribe) => unsubscribe());
        } else {
          unlisteners.push(...unsubscribers);
        }
      } catch (error) {
        notify("error", "Live updates unavailable", friendlyError(error));
      }
    }

    void subscribe();
    return () => {
      cancelled = true;
      dropPendingProgress();
      unlisteners.forEach((unsubscribe) => unsubscribe());
    };
  }, [notify, notifyBackendToast]);

  /* ---------------------------------------------------------------- */
  /* Persistence & appearance                                          */
  /* ---------------------------------------------------------------- */

  useEffect(() => {
    if (!ready) return;
    if (skipSettingsSave.current) {
      skipSettingsSave.current = false;
      return;
    }
    const timer = setTimeout(() => {
      void saveSettings(settings).catch((error) => {
        notify("error", "Preferences weren't saved", friendlyError(error));
      });
    }, 550);
    return () => clearTimeout(timer);
  }, [notify, ready, settings]);

  useEffect(() => {
    if (!ready) return;
    if (skipTextSave.current) {
      skipTextSave.current = false;
      return;
    }
    const timer = setTimeout(() => {
      void saveLastText(text).catch(() => {
        // The script is also saved when a session starts; a transient write
        // error here should not interrupt the writer's flow.
      });
    }, 550);
    return () => clearTimeout(timer);
  }, [ready, text]);

  // Layout effects, so children that read computed colours (the canvas scope)
  // always see the new palette in their own effects.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = resolvedTheme;
  }, [resolvedTheme]);

  useLayoutEffect(() => {
    applyPalette(colors, resolvedTheme);
    // `colors` is a fresh object each render; the key says when it changed.
  }, [paletteKey]);

  useLayoutEffect(() => {
    applyReducedMotion(reduceMotion);
  }, [reduceMotion]);

  useLayoutEffect(() => {
    document.documentElement.classList.toggle("low-detail", lowDetail);
  }, [lowDetail]);

  useLayoutEffect(() => {
    applyEditorLook(editorFont, editorSize);
  }, [editorFont, editorSize]);

  useEffect(() => {
    saveUiPrefs(uiPrefs);
  }, [uiPrefs]);

  useEffect(() => {
    const query = window.matchMedia(REDUCED_MOTION_QUERY);
    const update = () => setSystemReducesMotion(query.matches);
    update();
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);

  useEffect(() => {
    void setBackdropTheme(resolvedTheme === "dark");
  }, [resolvedTheme]);

  useEffect(() => {
    if (!ready) return;
    void setAlwaysOnTop(settings.alwaysOnTop).catch(() => {
      notify(
        "warning",
        "Couldn't change always-on-top",
        `${PLATFORM.osName} did not accept the window setting.`,
      );
    });
  }, [notify, ready, settings.alwaysOnTop]);

  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const update = () => setSystemDark(query.matches);
    update();
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);

  // Freeze decorative animation while the window is hidden in the tray.
  useEffect(() => {
    const update = () =>
      document.documentElement.classList.toggle("is-backgrounded", document.hidden);
    update();
    document.addEventListener("visibilitychange", update);
    return () => document.removeEventListener("visibilitychange", update);
  }, []);

  useEffect(() => {
    if (!ready) return;
    let disposed = false;
    let cleanupGeometry: (() => void) | undefined;
    let cleanupMaximize: (() => void) | undefined;

    void (async () => {
      try {
        const [maximizedNow, cleanupGeometryFn, cleanupMaximizeFn] = await Promise.all([
          isWindowMaximized(),
          onWindowGeometryChange(() => {
            void (async () => {
              try {
                if (await isWindowMaximized()) return;
                const bounds = await readWindowBounds();
                if (bounds) await saveWindowBounds(bounds);
              } catch {
                // Window geometry is best-effort persistence.
              }
            })();
          }),
          onWindowMaximizeChange(setMaximized),
        ]);
        if (disposed) {
          cleanupGeometryFn();
          cleanupMaximizeFn();
          return;
        }
        setMaximized(maximizedNow);
        cleanupGeometry = cleanupGeometryFn;
        cleanupMaximize = cleanupMaximizeFn;
      } catch {
        // Browser previews and unsupported window managers simply skip this.
      }
    })();

    return () => {
      disposed = true;
      cleanupGeometry?.();
      cleanupMaximize?.();
    };
  }, [ready]);

  /* ---------------------------------------------------------------- */
  /* First-run tour                                                    */
  /* ---------------------------------------------------------------- */

  useEffect(() => {
    if (!ready) return;
    recordExistingInstall();
    if (!isFirstLaunch()) return;
    // Let the boot screen fade first.
    const timer = setTimeout(() => setTourOpen(true), 450);
    return () => clearTimeout(timer);
  }, [ready]);

  const closeTour = useCallback(() => {
    setTourOpen(false);
    markTourSeen();
    setTab("type");
  }, [setTab]);

  const replayTour = useCallback(() => setTourOpen(true), []);

  // A session started from a hotkey or the tray ends the tour.
  useEffect(() => {
    if (tourOpen && engine.phase !== "idle") closeTour();
  }, [closeTour, engine.phase, tourOpen]);

  /* ---------------------------------------------------------------- */
  /* Updates                                                           */
  /* ---------------------------------------------------------------- */

  const runUpdateCheck = useCallback(async (manual: boolean) => {
    setUpdate((current) =>
      current.status === "downloading" || current.status === "installed"
        ? current
        : { status: "checking" },
    );
    const result = await checkForUpdate();
    setUpdate((current) =>
      current.status === "downloading" || current.status === "installed" ? current : result,
    );
    if (result.status === "available") setUpdateDismissed(false);
    if (manual && result.status === "current") {
      notify("success", "Up to date", `MrTyper ${__APP_VERSION__} is the latest version.`);
    }
    // A failed check on launch stays quiet: no network is not a problem.
    if (manual && result.status === "error") {
      notify("warning", "Couldn't check for updates", result.message);
    }
  }, [notify]);

  const checkUpdatesOnLaunch = useRef(true);
  useEffect(() => {
    if (!ready || !checkUpdatesOnLaunch.current) return;
    checkUpdatesOnLaunch.current = false;
    if (!isTauri || !settingsRef.current.checkUpdates) return;
    // Let the window settle first; the check never blocks anything.
    const timer = setTimeout(() => void runUpdateCheck(false), 2500);
    return () => clearTimeout(timer);
  }, [ready, runUpdateCheck]);

  const handleCheckUpdates = useCallback(() => {
    void runUpdateCheck(true);
  }, [runUpdateCheck]);

  const handleInstallUpdate = useCallback(() => {
    const current = update;
    if (current.status !== "available") return;
    if (!current.canInstall) {
      void openReleasePage().catch((error) => {
        notify("error", "Couldn't open the download page", friendlyError(error));
      });
      return;
    }
    if (enginePhaseRef.current !== "idle") {
      notify("warning", "A session is running", "Update once it has finished.");
      return;
    }
    const { version } = current;
    setUpdate({ status: "downloading", version, percent: null });
    void (async () => {
      try {
        await installUpdate((percent) => {
          setUpdate({ status: "downloading", version, percent });
        });
        setUpdate({ status: "installed", version });
      } catch (error) {
        setUpdate({ status: "available", version, canInstall: true });
        notify("error", "The update didn't install", friendlyError(error));
      }
    })();
  }, [notify, update]);

  const dismissUpdate = useCallback(() => setUpdateDismissed(true), []);

  useKonamiCode(() => {
    celebrate();
    notify("success", "Cheat code accepted", "+30 WPM of pure confidence. (The engine didn't change. You did.)");
  });

  /* ---------------------------------------------------------------- */
  /* Actions                                                           */
  /* ---------------------------------------------------------------- */

  const handleStart = useCallback(async () => {
    if (enginePhaseRef.current !== "idle") return;
    const script = textRef.current;
    if (!script.trim()) {
      notify(
        "warning",
        "Nothing to type yet",
        "Paste a script or write a few words first.",
      );
      return;
    }

    setLastRun(null);
    setEngine({
      ...EMPTY_ENGINE,
      phase: "countdown",
      countdown: settingsRef.current.typing.startDelaySecs,
      total: characterCount(script),
      typed: startAtRef.current ?? 0,
    });

    const from = startAtRef.current ?? 0;
    try {
      await startTyping({ text: script, settings: settingsRef.current, startAt: from });
    } catch (error) {
      setEngine((current) =>
        current.phase === "countdown" && current.runId === null ? EMPTY_ENGINE : current,
      );
      notify("error", "Couldn't start typing", friendlyError(error));
    }
  }, [notify]);

  const handleStop = useCallback(async () => {
    try {
      await stopTyping();
    } catch (error) {
      notify("error", "Couldn't stop typing", friendlyError(error));
    }
  }, [notify]);

  const handleEmergencyStop = useCallback(async () => {
    try {
      await emergencyStop();
    } catch (error) {
      notify("error", "Couldn't stop typing", friendlyError(error));
    }
  }, [notify]);

  const browserMissing = settings.typingTarget === "browser" && browser.state === "notInstalled";
  useEffect(() => {
    if (!ready || !PLATFORM.browserTarget) return;
    const refresh = () =>
      void getBrowserStatus()
        .then(setBrowser)
        .catch(() => undefined);
    refresh();
    // Notice the browser being installed while MrTyper is open.
    if (!browserMissing) return;
    const timer = setInterval(refresh, 2000);
    return () => clearInterval(timer);
  }, [ready, browserMissing]);

  const runBrowserAction = useCallback(
    async (action: () => Promise<void>) => {
      try {
        await action();
      } catch (error) {
        notify("error", "Browser trouble", friendlyError(error));
      }
    },
    [notify],
  );
  const handleOpenBrowser = useCallback(() => void runBrowserAction(openBrowser), [runBrowserAction]);
  const handleGetBrowser = useCallback(
    () => void runBrowserAction(openBrowserDownload),
    [runBrowserAction],
  );
  const handleSignInBrowser = useCallback(
    () => void runBrowserAction(signInBrowser),
    [runBrowserAction],
  );
  const handleCloseBrowser = useCallback(
    () => void runBrowserAction(closeBrowser),
    [runBrowserAction],
  );

  const handlePauseResume = useCallback(async () => {
    try {
      if (enginePhaseRef.current === "paused") {
        await resumeTyping();
      } else if (enginePhaseRef.current === "typing") {
        await pauseTyping();
      }
    } catch (error) {
      notify("error", "Pause toggle failed", friendlyError(error));
    }
  }, [notify]);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        if (!settingsRef.current.stopOnEsc) return;
        if (enginePhaseRef.current === "idle") return;
        event.preventDefault();
        void emergencyStop().catch(() => undefined);
        return;
      }
      if (event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey) {
        const index = ["1", "2", "3"].indexOf(event.key);
        if (index !== -1) {
          event.preventDefault();
          setTab(TAB_ORDER[index]);
        }
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [setTab]);

  // Editing the script keeps the start point only while the text before it
  // is unchanged; otherwise it no longer points at the same place.
  const handleTextChange = useCallback((next: string) => {
    const previous = textRef.current;
    setText(next);
    setStartAt((current) => {
      if (current === null) return null;
      const end = indexOfCodePoint(previous, current);
      return next.length > end && next.slice(0, end) === previous.slice(0, end)
        ? current
        : null;
    });
  }, []);

  const updateTyping = useCallback((patch: Partial<TypingSettings>) => {
    setSettings((current) => ({
      ...current,
      typing: { ...current.typing, ...patch },
    }));
  }, []);

  const updateSettings = useCallback((patch: Partial<AppSettings>) => {
    setSettings((current) => ({ ...current, ...patch }));
  }, []);

  const handleMotionChange = useCallback((next: MotionPref) => {
    setUiPrefs((current) => ({ ...current, motion: next }));
  }, []);

  const handleUiPrefsChange = useCallback((patch: Partial<UiPrefs>) => {
    setUiPrefs((current) => ({ ...current, ...patch }));
  }, []);

  const handleToggleTheme = useCallback(() => {
    const dark = document.documentElement.dataset.theme !== "light";
    setSettings((current) => ({ ...current, theme: dark ? "light" : "dark" }));
  }, []);

  const handleResetSettings = useCallback(() => {
    setSettings({
      ...DEFAULT_SETTINGS,
      typing: { ...DEFAULT_SETTINGS.typing },
    });
    notify(
      "success",
      "Back to the beginning",
      "Every preference has been restored to its default.",
    );
  }, [notify]);

  const handleSavePreset = useCallback(
    async (name: string): Promise<boolean> => {
      try {
        const preset = await savePreset(name, settingsRef.current.typing);
        setPresets((current) => [preset, ...current]);
        notify("success", "Preset saved", `“${preset.name}” is ready whenever you need it.`);
        return true;
      } catch (error) {
        notify("error", "Couldn't save preset", friendlyError(error));
        return false;
      }
    },
    [notify],
  );

  const handleRenamePreset = useCallback(
    async (id: string, name: string): Promise<boolean> => {
      try {
        const renamed = await renamePreset(id, name);
        setPresets((current) =>
          current.map((preset) => (preset.id === id ? renamed : preset)),
        );
        notify("success", "Preset renamed", `Now called “${renamed.name}”.`);
        return true;
      } catch (error) {
        notify("error", "Couldn't rename preset", friendlyError(error));
        return false;
      }
    },
    [notify],
  );

  const handleDeletePreset = useCallback(
    async (id: string): Promise<boolean> => {
      try {
        await deletePreset(id);
        setPresets((current) => current.filter((preset) => preset.id !== id));
        notify("info", "Preset deleted", "It has been removed from this device.");
        return true;
      } catch (error) {
        notify("error", "Couldn't delete preset", friendlyError(error));
        return false;
      }
    },
    [notify],
  );

  const handleLoadPreset = useCallback(
    (preset: Preset) => {
      if (enginePhaseRef.current !== "idle") {
        notify(
          "warning",
          "A session is running",
          "Finish or stop it before changing presets.",
        );
        return;
      }
      setSettings((current) => ({ ...current, typing: preset.typing }));
      setTab("type");
      notify("success", "Preset loaded", `“${preset.name}” is now setting the rhythm.`);
    },
    [notify, setTab],
  );

  const handleExportPresets = useCallback(
    async (chosen: Preset[]) => {
      if (!chosen.length) return;
      try {
        const path = await exportPresetsFile(presetFileName(chosen), presetFileContents(chosen));
        const what = chosen.length === 1 ? `“${chosen[0].name}”` : `${chosen.length} presets`;
        if (path) {
          notify("success", "Presets exported", `${what} saved to ${path}.`);
          void revealFile(path).catch(() => undefined);
        } else {
          notify("success", "Presets exported", `${what} downloaded as a file.`);
        }
      } catch (error) {
        notify("error", "Couldn't export presets", friendlyError(error));
      }
    },
    [notify],
  );

  const handleImportPresets = useCallback(
    async (file: File) => {
      try {
        if (file.size > 2_000_000) throw new Error("That file is too big to be a preset file.");
        const incoming = parsePresetFile(await file.text());
        const taken = new Set(presetsRef.current.map((preset) => preset.name.toLowerCase()));
        const added: Preset[] = [];
        for (const item of incoming) {
          const name = uniquePresetName(item.name, taken);
          taken.add(name.toLowerCase());
          added.push(await savePreset(name, item.typing));
        }
        setPresets((current) => [...added.reverse(), ...current]);
        notify(
          "success",
          "Presets imported",
          added.length === 1
            ? `“${added[0].name}” is ready to load.`
            : `${added.length} presets are ready to load.`,
        );
      } catch (error) {
        notify("error", "Couldn't import presets", friendlyError(error));
      }
    },
    [notify],
  );

  const openType = useCallback(() => setTab("type"), [setTab]);
  const openSettings = useCallback(() => setTab("settings"), [setTab]);

  const handleMinimize = useCallback(() => {
    void minimizeWindow();
  }, []);

  const handleMaximize = useCallback(() => {
    void toggleMaximizeWindow()
      .then(setMaximized)
      .catch(() => undefined);
  }, []);

  const handleClose = useCallback(() => {
    void (async () => {
      try {
        const bounds = await readWindowBounds();
        if (bounds) await saveWindowBounds(bounds);
      } catch {
        // Geometry persistence is best effort.
      }
      await hideWindow();
      if (!isTauri) {
        notify(
          "info",
          "Running in preview",
          `In the desktop app this button hides MrTyper to the ${PLATFORM.hideTarget}.`,
        );
      }
    })();
  }, [notify]);

  const isRunning = engine.phase !== "idle";
  const inBrowser = settings.typingTarget === "browser";
  // A browser session never claims Esc: it runs while other apps are in use.
  const escStops = settings.stopOnEsc && !inBrowser;
  const isCounting = ready && engine.phase === "countdown";

  return (
    <MotionConfig reducedMotion={reduceMotion ? "always" : "never"} transition={springSoft}>
      <div className={`frame${maximized ? " is-maximized" : ""}`}>
        <TitleBar
          maximized={maximized}
          hotkeyStart={settings.hotkeyStart}
          hotkeyPause={settings.hotkeyPause}
          stopOnEsc={escStops}
          onMinimize={handleMinimize}
          onMaximize={handleMaximize}
          onClose={handleClose}
        />

        {ready ? (
          <div className="shell">
            <Rail
              active={tab}
              theme={resolvedTheme}
              onChange={setTab}
              onToggleTheme={handleToggleTheme}
              onStartTour={replayTour}
              tourDisabled={isRunning}
            />
            <main className="main">
              <AnimatePresence initial={false} custom={direction}>
                <motion.div
                  key={tab}
                  className="page"
                  custom={direction}
                  variants={pageVariants}
                  initial="enter"
                  animate="center"
                  exit="exit"
                >
                  {tab === "type" ? (
                    <TypePage
                      settings={settings}
                      text={text}
                      engine={engine}
                      lastRun={lastRun}
                      paletteKey={paletteKey}
                      showScope={showScope}
                      lowDetail={lowDetail}
                      startAt={startAt}
                      onStartAtChange={setStartAt}
                      onTextChange={handleTextChange}
                      onTypingChange={updateTyping}
                      onStart={handleStart}
                      onStop={handleStop}
                      onPauseResume={handlePauseResume}
                      onOpenSettings={openSettings}
                      browser={browser}
                      onSettingsChange={updateSettings}
                      onOpenBrowser={handleOpenBrowser}
                      onSignInBrowser={handleSignInBrowser}
                      onCloseBrowser={handleCloseBrowser}
                      onGetBrowser={handleGetBrowser}
                      notify={notify}
                    />
                  ) : null}
                  {tab === "presets" ? (
                    <PresetsPage
                      presets={presets}
                      settings={settings}
                      onSavePreset={handleSavePreset}
                      onRenamePreset={handleRenamePreset}
                      onDeletePreset={handleDeletePreset}
                      onLoadPreset={handleLoadPreset}
                      onExportPresets={handleExportPresets}
                      onImportPresets={handleImportPresets}
                      onStartFresh={openType}
                      notify={notify}
                    />
                  ) : null}
                  {tab === "settings" ? (
                    <SettingsPage
                      settings={settings}
                      running={isRunning}
                      palette={palette}
                      customPalettes={customPalettes}
                      motion={motionPref}
                      editorFont={editorFont}
                      editorSize={editorSize}
                      showScope={showScope}
                      lowDetailTyping={lowDetailTyping}
                      systemReducesMotion={systemReducesMotion}
                      update={update}
                      onMotionChange={handleMotionChange}
                      onUiPrefsChange={handleUiPrefsChange}
                      onCheckUpdates={handleCheckUpdates}
                      onInstallUpdate={handleInstallUpdate}
                      onTypingChange={updateTyping}
                      onSettingsChange={updateSettings}
                      onResetSettings={handleResetSettings}
                      onEmergencyStop={handleEmergencyStop}
                      onReplayTour={replayTour}
                    />
                  ) : null}
                </motion.div>
              </AnimatePresence>
            </main>
          </div>
        ) : (
          <div />
        )}

        <AnimatePresence>
          {ready ? null : (
            <motion.div
              key="boot"
              className="boot"
              exit={{ opacity: 0 }}
              transition={{ duration: 0.22 }}
            >
              <Logo className="boot-mark" blink />
              <span className="boot-word" aria-label="Loading MrTyper">
                {Array.from(BOOT_WORD).map((letter, index) => (
                  <span key={index} style={{ "--i": index } as CSSProperties}>
                    {letter}
                  </span>
                ))}
              </span>
            </motion.div>
          )}
        </AnimatePresence>

        <CountdownOverlay
          open={isCounting}
          countdown={engine.countdown}
          total={settings.typing.startDelaySecs}
          stopOnEsc={escStops}
          inBrowser={inBrowser}
          onCancel={handleStop}
        />
        {ready ? (
          <UpdateBanner
            update={update}
            dismissed={updateDismissed}
            busy={isRunning}
            onInstall={handleInstallUpdate}
            onDismiss={dismissUpdate}
          />
        ) : null}
        {ready ? (
          <Tour
            open={tourOpen}
            context={{
              hotkeyStart: settings.hotkeyStart,
              hotkeyPause: settings.hotkeyPause,
              startDelaySecs: settings.typing.startDelaySecs,
              stopOnEsc: settings.stopOnEsc,
            }}
            onTabChange={setTab}
            onClose={closeTour}
          />
        ) : null}
        <ToastHost toasts={toasts} onDismiss={dismissToast} />
        <div id="overlay-root" />
      </div>
    </MotionConfig>
  );
}

export default App;
