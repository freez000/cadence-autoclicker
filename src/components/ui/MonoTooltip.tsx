import {
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";

interface MonoTooltipProps {
  text: string;
  children: ReactNode;
  placement?: "top" | "bottom";
  delayMs?: number;
}

export function MonoTooltip({
  text,
  children,
  placement = "top",
  delayMs = 150,
}: MonoTooltipProps) {
  const hostRef = useRef<HTMLSpanElement | null>(null);
  const tipRef = useRef<HTMLSpanElement | null>(null);
  const timerRef = useRef<number | null>(null);
  const [open, setOpen] = useState(false);
  const [coords, setCoords] = useState<{ top: number; left: number; actual: "top" | "bottom" } | null>(null);

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const hideNow = useCallback(() => {
    clearTimer();
    setOpen(false);
  }, [clearTimer]);

  const scheduleShow = useCallback(() => {
    if (!text) return;
    clearTimer();
    timerRef.current = window.setTimeout(() => {
      setOpen(true);
    }, delayMs);
  }, [clearTimer, delayMs, text]);

  useLayoutEffect(() => {
    if (!open || !hostRef.current) return;
    const hostRect = hostRef.current.getBoundingClientRect();
    const tipWidth = tipRef.current?.offsetWidth ?? 160;
    const tipHeight = tipRef.current?.offsetHeight ?? 26;
    const margin = 8;
    const gap = 7;

    let actual: "top" | "bottom" = placement;
    if (placement === "top" && hostRect.top - gap - tipHeight < margin) {
      actual = "bottom";
    } else if (placement === "bottom" && hostRect.bottom + gap + tipHeight > window.innerHeight - margin) {
      actual = "top";
    }

    const top =
      actual === "top" ? hostRect.top - gap - tipHeight : hostRect.bottom + gap;
    const rawLeft = hostRect.left + hostRect.width / 2 - tipWidth / 2;
    const left = Math.min(
      Math.max(margin, rawLeft),
      Math.max(margin, window.innerWidth - tipWidth - margin)
    );
    setCoords({ top, left, actual });
  }, [open, placement, text]);

  useEffect(() => {
    if (!open) return;
    const onDismiss = () => hideNow();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") hideNow();
    };
    window.addEventListener("scroll", onDismiss, true);
    window.addEventListener("blur", onDismiss);
    window.addEventListener("resize", onDismiss);
    window.addEventListener("mousedown", onDismiss, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("scroll", onDismiss, true);
      window.removeEventListener("blur", onDismiss);
      window.removeEventListener("resize", onDismiss);
      window.removeEventListener("mousedown", onDismiss, true);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [hideNow, open]);

  useEffect(() => () => clearTimer(), [clearTimer]);

  if (!text) return <>{children}</>;

  return (
    <span
      ref={hostRef}
      className="mono-tooltip-host"
      onMouseEnter={scheduleShow}
      onMouseLeave={hideNow}
      onMouseDown={hideNow}
      onPointerDown={hideNow}
      onFocus={scheduleShow}
      onBlur={hideNow}
    >
      {children}
      {open &&
        typeof document !== "undefined" &&
        createPortal(
          <span
            ref={tipRef}
            role="tooltip"
            className="mono-tooltip-portal"
            data-placement={coords?.actual ?? placement}
            style={{
              top: coords ? `${coords.top}px` : "-9999px",
              left: coords ? `${coords.left}px` : "-9999px",
              opacity: coords ? 1 : 0,
            }}
          >
            {text}
          </span>,
          document.body
        )}
    </span>
  );
}
