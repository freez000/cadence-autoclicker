import { memo, useEffect, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  Copy,
  Keyboard,
  Layers,
  Minus,
  Mouse,
  Pencil,
  PictureInPicture2,
  Pin,
  PinOff,
  Plus,
  Settings2,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-react";

import type { I18nStrings } from "../lib/i18n";
import { useSaveFlash } from "../lib/inputVisualStore";
import { bridge } from "../lib/tauriBridge";
import type { Profile, TabId } from "../types/cadence";
import { BrandMark } from "./BrandMark";
import { MonoTooltip } from "./ui/MonoTooltip";

function SaveFlashCheck({ label }: { label: string }) {
  const saved = useSaveFlash();
  return (
    <Check
      size={12}
      strokeWidth={2}
      className="save-flash"
      data-saved={saved}
      aria-label={label}
    />
  );
}

function SaveFlashLabel({ label }: { label: string }) {
  const saved = useSaveFlash();
  return (
    <span className="save-flash" data-saved={saved}>
      {label}
    </span>
  );
}

interface TitlebarProps {
  activeTab: TabId;
  onSelectTab: (tab: TabId) => void;
  profiles: Profile[];
  activeProfileId: string;
  onSwitchProfile: (id: string) => void;
  onCreateProfile: () => void;
  onRenameProfile: (id: string, name: string) => void;
  onDuplicateProfile: (id: string) => void;
  onDeleteProfile: (id: string) => void;
  alwaysOnTop: boolean;
  onToggleAlwaysOnTop: () => void;
  hudVisible: boolean;
  onToggleHud: () => void;
  onMinimize: () => void;
  onClose: () => void;
  strings: I18nStrings;
}

export const Titlebar = memo(function Titlebar({
  activeTab,
  onSelectTab,
  profiles,
  activeProfileId,
  onSwitchProfile,
  onCreateProfile,
  onRenameProfile,
  onDuplicateProfile,
  onDeleteProfile,
  alwaysOnTop,
  onToggleAlwaysOnTop,
  hudVisible,
  onToggleHud,
  onMinimize,
  onClose,
  strings,
}: TitlebarProps) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  const activeProfile = profiles.find((p) => p.id === activeProfileId) ?? profiles[0];

  useEffect(() => {
    function handleOutside(e: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
        setEditingId(null);
        setConfirmDeleteId(null);
      }
    }
    if (menuOpen) {
      document.addEventListener("mousedown", handleOutside);
    }
    return () => document.removeEventListener("mousedown", handleOutside);
  }, [menuOpen]);

  const tabs: Array<{ id: TabId; label: string; icon: typeof Mouse }> = [
    { id: "mouse", label: strings.tabMouse, icon: Mouse },
    { id: "keyboard", label: strings.tabKeyboard, icon: Keyboard },
    { id: "macro", label: strings.tabMacro, icon: Layers },
    { id: "settings", label: strings.tabSettings, icon: Settings2 },
  ];

  function commitRename(id: string) {
    const trimmed = editingName.trim();
    if (trimmed.length > 0) {
      onRenameProfile(id, trimmed);
    }
    setEditingId(null);
  }

  function handleDragMouseDown(e: React.MouseEvent) {
    if (e.button !== 0) return;
    if (e.detail >= 2) {
      // Never maximize / fullscreen on double-click.
      e.preventDefault();
      return;
    }
    void bridge.startDraggingMain();
  }

  return (
    <header className="titlebar">
      <div className="titlebar-left">
        <div className="brand" onMouseDown={handleDragMouseDown}>
          <BrandMark />
          <span>CADENCE</span>
        </div>

        <nav className="nav-tabs" aria-label="Main navigation">
          {tabs.map((tab) => {
            const Icon = tab.icon;
            return (
              <button
                key={tab.id}
                type="button"
                className="nav-tab"
                data-active={activeTab === tab.id}
                onClick={() => onSelectTab(tab.id)}
              >
                <Icon size={14} strokeWidth={1.75} />
                <span>{tab.label}</span>
              </button>
            );
          })}
        </nav>
      </div>

      <div className="titlebar-spacer" onMouseDown={handleDragMouseDown} />

      <div className="titlebar-right">
        <div className="profile-menu-wrap" ref={wrapRef}>
          <button
            type="button"
            className="profile-pill"
            onClick={() => setMenuOpen((o) => !o)}
            aria-expanded={menuOpen}
            aria-label={strings.profiles}
          >
            <SlidersHorizontal size={12} strokeWidth={1.75} />
            <span className="profile-pill-name">{activeProfile?.name ?? "Default"}</span>
            <SaveFlashCheck label={strings.autoSaved} />
            <ChevronDown size={12} strokeWidth={1.75} />
          </button>

          {menuOpen && (
            <div className="profile-popover" role="menu">
              <div className="profile-popover-header">
                <span>{strings.profiles}</span>
                <SaveFlashLabel label={strings.autoSaved} />
              </div>
              <div className="profile-list">
                {profiles.map((p) => {
                  const isActive = p.id === activeProfileId;
                  const isEditing = editingId === p.id;
                  const isConfirming = confirmDeleteId === p.id;
                  return (
                    <div
                      key={p.id}
                      className="profile-row"
                      data-active={isActive}
                      onClick={() => {
                        if (!isEditing) {
                          onSwitchProfile(p.id);
                        }
                      }}
                    >
                      <div className="profile-row-meta">
                        {isEditing ? (
                          <input
                            className="input"
                            style={{ width: "100%", height: 22 }}
                            value={editingName}
                            autoFocus
                            onClick={(e) => e.stopPropagation()}
                            onChange={(e) => setEditingName(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") commitRename(p.id);
                              if (e.key === "Escape") setEditingId(null);
                            }}
                            onBlur={() => commitRename(p.id)}
                          />
                        ) : (
                          <>
                            <div className="profile-row-title">{p.name}</div>
                            <div className="profile-row-sub">
                              {p.mouse.cps} CPS / {p.keyboard.target_label}
                            </div>
                          </>
                        )}
                      </div>

                      {!isEditing && (
                        <div className="profile-row-actions" onClick={(e) => e.stopPropagation()}>
                          {isConfirming ? (
                            <button
                              type="button"
                              className="btn btn-sm btn-inverted"
                              onClick={() => {
                                onDeleteProfile(p.id);
                                setConfirmDeleteId(null);
                              }}
                            >
                              {strings.confirm}
                            </button>
                          ) : (
                            <>
                              <button
                                type="button"
                                className="icon-btn"
                                aria-label={strings.rename}
                                onClick={() => {
                                  setEditingId(p.id);
                                  setEditingName(p.name);
                                }}
                              >
                                <Pencil size={12} strokeWidth={1.75} />
                              </button>
                              <button
                                type="button"
                                className="icon-btn"
                                aria-label={strings.duplicate}
                                onClick={() => onDuplicateProfile(p.id)}
                              >
                                <Copy size={12} strokeWidth={1.75} />
                              </button>
                              {profiles.length > 1 && (
                                <button
                                  type="button"
                                  className="icon-btn icon-btn--danger"
                                  aria-label={strings.delete}
                                  onClick={() => setConfirmDeleteId(p.id)}
                                >
                                  <Trash2 size={12} strokeWidth={1.75} />
                                </button>
                              )}
                            </>
                          )}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
              <div className="profile-popover-footer">
                <button
                  type="button"
                  className="btn btn-sm"
                  style={{ width: "100%" }}
                  onClick={() => {
                    onCreateProfile();
                    setMenuOpen(false);
                  }}
                >
                  <Plus size={12} strokeWidth={1.75} />
                  <span>{strings.newProfile}</span>
                </button>
              </div>
            </div>
          )}
        </div>

        <MonoTooltip text={strings.tipPin} placement="bottom">
          <button
            type="button"
            className="icon-btn icon-btn--pin"
            data-active={alwaysOnTop}
            aria-label={strings.alwaysOnTop}
            onClick={onToggleAlwaysOnTop}
          >
            {alwaysOnTop ? (
              <Pin size={14} strokeWidth={1.75} />
            ) : (
              <PinOff size={14} strokeWidth={1.75} />
            )}
          </button>
        </MonoTooltip>

        <MonoTooltip text={strings.tipHud} placement="bottom">
          <button
            type="button"
            className="icon-btn icon-btn--hud"
            data-active={hudVisible}
            aria-label={strings.toggleHud}
            onClick={onToggleHud}
          >
            <PictureInPicture2 size={14} strokeWidth={1.75} />
          </button>
        </MonoTooltip>

        <button
          type="button"
          className="icon-btn icon-btn--min"
          aria-label={strings.minimize}
          onClick={onMinimize}
        >
          <Minus size={14} strokeWidth={1.75} />
        </button>

        <button
          type="button"
          className="icon-btn icon-btn--close"
          aria-label={strings.close}
          onClick={onClose}
        >
          <X size={14} strokeWidth={1.75} />
        </button>
      </div>
    </header>
  );
});
