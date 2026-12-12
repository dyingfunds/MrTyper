import { AnimatePresence, motion } from "framer-motion";
import { ArrowLeft, ArrowRight, Lightbulb, X } from "lucide-react";
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { createPortal } from "react-dom";
import { TOUR_STEPS, type TourContext } from "../lib/tour";
import type { TabId } from "../types";

interface TourProps {
  open: boolean;
  context: TourContext;
  onTabChange: (tab: TabId) => void;
  /** Called when the tour is finished or skipped. */
  onClose: () => void;
}

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

const CARD_WIDTH = 360;
const MIN_CARD_WIDTH = 300;
/** Gap between a scrolling page's top and a revealed target. */
const REVEAL_TOP = 20;
const GAP = 14;
const EDGE = 16;
const SPOT_PAD = 6;
/** Re-measure while a page transition or scroll settles. */
const SETTLE_DELAYS = [0, 90, 240, 420, 700];

const FOCUSABLE = "button:not([disabled])";

function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

interface CardPlace {
  x: number;
  y: number;
  width: number;
}

/**
 * Where the card goes: beside the target if there's room (narrowing a little
 * if that helps), else below or above it, so it never covers what it points at.
 */
function placeCard(spot: Box | null, layer: DOMRect, cardHeight: number): CardPlace {
  const full = Math.min(CARD_WIDTH, layer.width - EDGE * 2);
  if (!spot) {
    return {
      x: (layer.width - full) / 2,
      y: Math.max(EDGE, (layer.height - cardHeight) / 2),
      width: full,
    };
  }

  const maxY = layer.height - cardHeight - EDGE;
  const alignY = clamp(spot.y, EDGE, maxY);
  const right = layer.width - EDGE - (spot.x + spot.w + GAP);
  const left = spot.x - GAP - EDGE;

  if (right >= MIN_CARD_WIDTH && right >= left) {
    return { x: spot.x + spot.w + GAP, y: alignY, width: Math.min(full, right) };
  }
  if (left >= MIN_CARD_WIDTH) {
    const width = Math.min(full, left);
    return { x: spot.x - GAP - width, y: alignY, width };
  }
  const alignX = clamp(spot.x + spot.w - full, EDGE, layer.width - full - EDGE);
  if (spot.y + spot.h + GAP + cardHeight <= layer.height - EDGE) {
    return { x: alignX, y: spot.y + spot.h + GAP, width: full };
  }
  if (spot.y - GAP - cardHeight >= EDGE) {
    return { x: alignX, y: spot.y - GAP - cardHeight, width: full };
  }
  // A target that fills the window: sit inside its lower right corner.
  return {
    x: alignX,
    y: clamp(spot.y + spot.h - cardHeight - GAP, EDGE, maxY),
    width: full,
  };
}

/**
 * Inside a scrolling page, bring the target near the top so the card fits
 * below it; elsewhere centre it.
 */
function revealTarget(element: HTMLElement) {
  const scroller = element.closest<HTMLElement>(".page-scroll");
  if (!scroller) {
    element.scrollIntoView({ block: "center", behavior: "instant" as ScrollBehavior });
    return;
  }
  const offset =
    element.getBoundingClientRect().top - scroller.getBoundingClientRect().top - REVEAL_TOP;
  scroller.scrollTop += offset;
}

export function Tour({ open, context, onTabChange, onClose }: TourProps) {
  const [index, setIndex] = useState(0);
  const [spot, setSpot] = useState<Box | null>(null);
  const [empty, setEmpty] = useState(true);
  const [card, setCard] = useState<CardPlace | null>(null);
  const layerRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const nextRef = useRef<HTMLButtonElement>(null);
  const titleId = useId();
  const bodyId = useId();

  const step = TOUR_STEPS[index];
  const last = index === TOUR_STEPS.length - 1;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  // Each opening starts from the first step.
  useEffect(() => {
    if (open) setIndex(0);
  }, [open]);

  const measure = useCallback(() => {
    const layer = layerRef.current;
    if (!layer) return;
    const layerBox = layer.getBoundingClientRect();
    const element = step.target
      ? document.querySelector<HTMLElement>(`[data-tour="${step.target}"]`)
      : null;
    let next: Box | null = null;
    if (element) {
      const rect = element.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        const x = Math.max(rect.left - layerBox.left - SPOT_PAD, 4);
        const y = Math.max(rect.top - layerBox.top - SPOT_PAD, 4);
        next = {
          x,
          y,
          w: Math.min(rect.right - layerBox.left + SPOT_PAD, layerBox.width - 4) - x,
          h: Math.min(rect.bottom - layerBox.top + SPOT_PAD, layerBox.height - 4) - y,
        };
      }
    }
    setSpot(next ?? { x: layerBox.width / 2, y: layerBox.height / 2, w: 0, h: 0 });
    setEmpty(next === null);
    setCard(placeCard(next, layerBox, cardRef.current?.offsetHeight ?? 240));
  }, [step]);

  // Go to the step's page, bring its target into view, then follow it while
  // the page settles.
  useLayoutEffect(() => {
    if (!open) return;
    if (step.tab) onTabChange(step.tab);
    const timers = SETTLE_DELAYS.map((delay, order) =>
      window.setTimeout(() => {
        // Once early and again after the page transition (320 ms) settles.
        if ((order === 1 || order === 3) && step.target) {
          const element = document.querySelector<HTMLElement>(`[data-tour="${step.target}"]`);
          if (element) revealTarget(element);
        }
        measure();
      }, delay),
    );
    return () => timers.forEach((timer) => window.clearTimeout(timer));
  }, [open, step, measure, onTabChange]);

  useEffect(() => {
    if (!open) return;
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [open, measure]);

  useEffect(() => {
    if (!open) return;
    const timer = window.setTimeout(() => nextRef.current?.focus(), 60);
    return () => window.clearTimeout(timer);
  }, [open, index]);

  const indexRef = useRef(index);
  indexRef.current = index;

  const goNext = useCallback(() => {
    if (indexRef.current >= TOUR_STEPS.length - 1) onCloseRef.current();
    else setIndex(indexRef.current + 1);
  }, []);

  const goBack = useCallback(() => {
    setIndex((current) => Math.max(0, current - 1));
  }, []);

  // While the tour is open its keys win, and the app's tab shortcuts wait.
  useEffect(() => {
    if (!open) return;
    function handleKeyDown(event: KeyboardEvent) {
      const tabSwitch =
        event.ctrlKey && !event.altKey && !event.shiftKey && ["1", "2", "3"].includes(event.key);
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
        onCloseRef.current();
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        goNext();
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        goBack();
      } else if (tabSwitch) {
        event.preventDefault();
        event.stopImmediatePropagation();
      } else if (event.key === "Tab" && cardRef.current) {
        const nodes = Array.from(cardRef.current.querySelectorAll<HTMLElement>(FOCUSABLE));
        if (!nodes.length) return;
        const first = nodes[0];
        const lastNode = nodes[nodes.length - 1];
        const inside = cardRef.current.contains(document.activeElement);
        if (!inside || (event.shiftKey && document.activeElement === first)) {
          event.preventDefault();
          (event.shiftKey ? lastNode : first).focus();
        } else if (!event.shiftKey && document.activeElement === lastNode) {
          event.preventDefault();
          first.focus();
        }
      }
    }
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [open, goNext, goBack]);

  const host =
    typeof document === "undefined"
      ? null
      : document.getElementById("overlay-root") ?? document.body;
  if (!host) return null;

  const spotStyle: CSSProperties = spot
    ? { transform: `translate(${spot.x}px, ${spot.y}px)`, width: spot.w, height: spot.h }
    : { left: "50%", top: "50%", width: 0, height: 0 };

  return createPortal(
    <AnimatePresence>
      {open ? (
        <motion.div
          key="tour"
          ref={layerRef}
          className="tour-layer"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0, transition: { duration: 0.16 } }}
          transition={{ duration: 0.22 }}
        >
          <div
            className={empty ? "tour-spot is-empty" : "tour-spot"}
            style={spotStyle}
            aria-hidden="true"
          />
          <div
            ref={cardRef}
            className="tour-card"
            role="dialog"
            aria-modal="true"
            aria-labelledby={titleId}
            aria-describedby={bodyId}
            style={{
              width: card ? card.width : `min(${CARD_WIDTH}px, calc(100% - ${EDGE * 2}px))`,
              transform: card ? `translate(${card.x}px, ${card.y}px)` : undefined,
              visibility: card ? "visible" : "hidden",
            }}
          >
            <div className="tour-head">
              <span className="tour-kicker label">{step.kicker}</span>
              <button
                type="button"
                className="icon-btn tour-close"
                aria-label="Skip the tour"
                title="Skip the tour (Esc)"
                onClick={onClose}
              >
                <X size={15} strokeWidth={1.8} />
              </button>
            </div>
            <div className="tour-content" key={step.id}>
              <h2 id={titleId} className="tour-title">
                {step.title}
              </h2>
              <p id={bodyId} className="tour-body" aria-live="polite">
                {step.body(context)}
              </p>
              {step.tip ? (
                <p className="tour-tip">
                  <Lightbulb size={14} strokeWidth={1.8} aria-hidden="true" />
                  <span>{step.tip(context)}</span>
                </p>
              ) : null}
            </div>
            <div className="tour-foot">
              <span className="tour-count">
                {index + 1} of {TOUR_STEPS.length}
                <span className="tour-meter" aria-hidden="true">
                  <i style={{ width: `${((index + 1) / TOUR_STEPS.length) * 100}%` }} />
                </span>
              </span>
              <div className="tour-actions">
                {index === 0 ? (
                  <button type="button" className="btn btn-sm tour-skip" onClick={onClose}>
                    Skip tour
                  </button>
                ) : (
                  <button type="button" className="btn btn-sm" onClick={goBack}>
                    <ArrowLeft size={13} strokeWidth={2} />
                    Back
                  </button>
                )}
                <button
                  ref={nextRef}
                  type="button"
                  className="btn btn-sm btn-primary"
                  onClick={goNext}
                >
                  {last ? "Get started" : index === 0 ? "Show me around" : "Next"}
                  {last ? null : <ArrowRight size={13} strokeWidth={2} />}
                </button>
              </div>
            </div>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>,
    host,
  );
}
