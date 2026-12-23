import { motion } from "framer-motion";
import { AppWindow, Globe } from "lucide-react";
import { memo } from "react";
import { springSnappy } from "../lib/motion";
import { cn } from "../lib/utils";
import type { BrowserStatus, TypingTarget } from "../types";
import { Button } from "./ui/Button";

interface TargetBarProps {
  target: TypingTarget;
  browser: BrowserStatus;
  /** A session is running, so the target can't change. */
  locked: boolean;
  onTargetChange: (target: TypingTarget) => void;
  onOpenBrowser: () => void;
  onSignIn: () => void;
  onCloseBrowser: () => void;
  onGetBrowser: () => void;
}

const OPTIONS: Array<{ id: TypingTarget; label: string; icon: typeof Globe }> = [
  { id: "active", label: "Active window", icon: AppWindow },
  { id: "browser", label: "Browser window", icon: Globe },
];

/** What's going on with the browser, and what to do next. */
function describe(browser: BrowserStatus, locked: boolean): { tone: string; text: string } {
  switch (browser.state) {
    case "notInstalled":
      return { tone: "is-warn", text: "Needs the Brave browser, which isn't installed." };
    case "starting":
      return { tone: "", text: "Opening the browser…" };
    case "signingIn":
      return {
        tone: "is-warn",
        text: "Sign in, then close that browser window. It reopens ready to type.",
      };
    case "connected":
      if (locked) return { tone: "is-ok", text: "Connected. Locked onto one tab for this run." };
      return browser.ready
        ? { tone: "is-ok", text: `Connected. Types into “${browser.tab || "untitled tab"}”.` }
        : { tone: "is-warn", text: "Connected. Click where the text should go." };
    default:
      return browser.message
        ? { tone: "is-warn", text: browser.message }
        : { tone: "", text: "Not connected. Open the browser, then click where the text should go." };
  }
}

/** Where the keys go: the focused window, or MrTyper's own browser. */
export const TargetBar = memo(function TargetBar({
  target,
  browser,
  locked,
  onTargetChange,
  onOpenBrowser,
  onSignIn,
  onCloseBrowser,
  onGetBrowser,
}: TargetBarProps) {
  const status = describe(browser, locked);
  return (
    <section className="panel target-bar" aria-label="Where to type">
      <div className="segmented" role="radiogroup" aria-label="Type into">
        {OPTIONS.map(({ id, label, icon: Icon }) => {
          const active = target === id;
          return (
            <button
              key={id}
              type="button"
              role="radio"
              aria-checked={active}
              className={cn("segmented-option", active && "is-active")}
              disabled={locked}
              onClick={() => onTargetChange(id)}
            >
              {active ? (
                <motion.span
                  layoutId="target-pill"
                  className="segmented-pill"
                  transition={springSnappy}
                />
              ) : null}
              <Icon size={14} strokeWidth={1.9} />
              <span>{label}</span>
            </button>
          );
        })}
      </div>
      {target === "browser" ? (
        <>
          <span className="target-status" role="status" title={status.text}>
            <span className={cn("led", status.tone)} />
            <span>{status.text}</span>
          </span>
          <div className="target-actions">
            {browser.state === "notInstalled" ? (
              <Button
                size="sm"
                variant="primary"
                onClick={onGetBrowser}
                title="Opens brave.com. MrTyper notices once Brave is installed."
              >
                Get Brave
              </Button>
            ) : null}
            {browser.state === "closed" ? (
              <>
                <Button size="sm" onClick={onSignIn} title="Open it without a connection, to sign in to Google">
                  Sign in
                </Button>
                <Button size="sm" variant="primary" onClick={onOpenBrowser}>
                  Open browser
                </Button>
              </>
            ) : null}
            {browser.state === "connected" && !locked ? (
              <Button size="sm" onClick={onCloseBrowser}>
                Close browser
              </Button>
            ) : null}
          </div>
        </>
      ) : (
        <span className="target-status">
          <span>Types into whichever window has focus.</span>
        </span>
      )}
    </section>
  );
});
