import { useEffect, useRef } from "react";
import type { LucideIcon } from "lucide-react";

export interface ContextMenuItem {
  id: string;
  label: string;
  shortcut?: string;
  icon?: LucideIcon;
  separator?: boolean;
  onSelect: () => void;
}

interface ContextMenuProps {
  open: boolean;
  x: number;
  y: number;
  items: ContextMenuItem[];
  onClose: () => void;
}

export function ContextMenu({ open, x, y, items, onClose }: ContextMenuProps) {
  const ref = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    function onDown(e: MouseEvent) {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        onClose();
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onClose();
    }
    document.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open, onClose]);

  if (!open) return null;

  const vw = typeof window !== "undefined" ? window.innerWidth : 980;
  const vh = typeof window !== "undefined" ? window.innerHeight : 640;
  const left = Math.min(x, Math.max(8, vw - 220));
  const top = Math.min(y, Math.max(8, vh - items.length * 30 - 16));

  return (
    <div
      ref={ref}
      className="mono-ctx-menu"
      role="menu"
      style={{ left, top }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((item) => {
        if (item.separator) {
          return <div key={item.id} className="mono-ctx-sep" />;
        }
        const Icon = item.icon;
        return (
          <button
            key={item.id}
            type="button"
            role="menuitem"
            className="mono-ctx-item"
            onClick={() => {
              item.onSelect();
              onClose();
            }}
          >
            <span className="row-inline">
              {Icon && <Icon size={13} strokeWidth={1.75} />}
              <span>{item.label}</span>
            </span>
            {item.shortcut && <span className="mono-ctx-shortcut">{item.shortcut}</span>}
          </button>
        );
      })}
    </div>
  );
}
