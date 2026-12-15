import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { dismiss, onUiSettings } from "../lib/ipc";
import type { SettingsPayload } from "../window";

type Corner = SettingsPayload["corner"];

const DEFAULT_SETTINGS: SettingsPayload = {
  corner: "bottom_right",
  start_with_windows: true,
  first_run_done: false,
  auto_hide_idle: true,
  hide_puck: false,
  toggle_shortcut: "Control+Alt+C",
};

const CORNERS: { id: Corner; label: string }[] = [
  { id: "top_left", label: "Top left" },
  { id: "top_right", label: "Top right" },
  { id: "bottom_left", label: "Bottom left" },
  { id: "bottom_right", label: "Bottom right" },
];

export function SettingsPanel({ initial }: { initial: SettingsPayload }) {
  const [settings, setSettings] = useState({ ...DEFAULT_SETTINGS, ...initial });
  const [shortcutDraft, setShortcutDraft] = useState(settings.toggle_shortcut);
  const [shortcutStatus, setShortcutStatus] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const current = useRef(settings);
  const saves = useRef(Promise.resolve());

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    void readShortcutStatus().then((status) => {
      if (active) setShortcutStatus(status);
    });
    const unlistenSettings = onUiSettings((updated) => {
      if (!active) return;
      if (updated.toggle_shortcut !== current.current.toggle_shortcut) {
        setShortcutDraft(updated.toggle_shortcut);
      }
      current.current = updated;
      setSettings(updated);
    });
    return () => {
      active = false;
      void unlistenSettings.then((unlisten) => unlisten());
    };
  }, []);

  // A shortcut blur and a click on a switch can arrive in the same frame.
  // Apply each edit to the last successful save, never to a stale render.
  const save = (change: (value: SettingsPayload) => Partial<SettingsPayload>) => {
    saves.current = saves.current.then(async () => {
      const patch = change(current.current);
      const next = { ...current.current, ...patch };
      setProblem(null);
      try {
        const updated = isTauri()
          ? await invoke<SettingsPayload>("set_settings", { settings: next })
          : next;
        current.current = updated;
        setSettings(updated);
        if ("toggle_shortcut" in patch) {
          setShortcutStatus(isTauri() ? await readShortcutStatus() : null);
        }
      } catch (error) {
        const message = typeof error === "string" ? error : "Couldn’t save settings. Try again.";
        if ("toggle_shortcut" in patch) setShortcutStatus(message);
        else setProblem(message);
      }
    });
  };

  const toggleSetting = (key: "start_with_windows" | "auto_hide_idle" | "hide_puck") =>
    save((value) => ({ [key]: !value[key] }));

  return (
    <section className="card panel settings-panel" role="dialog" aria-label="Settings">
      <header className="settings-header">
        <SlateMark />
        <h2>Settings</h2>
        <button
          className="settings-close"
          type="button"
          aria-label="Close settings"
          onClick={() => void dismiss()}
        >
          ×
        </button>
      </header>

      {problem && <div className="ask-problem" role="alert">{problem}</div>}
      <div className="settings-body">
        <div className="settings-label">Which corner</div>
        <div className="settings-corners">
          {CORNERS.map(({ id, label }) => (
            <button
              className={`corner-option${settings.corner === id ? " selected" : ""}`}
              type="button"
              aria-pressed={settings.corner === id}
              key={id}
              onClick={() => save(() => ({ corner: id }))}
            >
              <span className={`corner-screen ${id}`} aria-hidden="true">
                <span className="corner-taskbar" />
                <span className="corner-show-desktop" />
                <span className="corner-puck" />
                {settings.corner === id && <span className="corner-gap" />}
              </span>
              <span className="corner-label">{label}</span>
            </button>
          ))}
        </div>

        <p className="settings-note">
          Bottom corners sit <strong>just above the taskbar</strong>, clear of the Show desktop
          strip at the far right.
        </p>

        <SettingsToggle
          title="Start with Windows"
          note="Rests in the corner when you sign in."
          checked={settings.start_with_windows}
          onChange={() => toggleSetting("start_with_windows")}
        />
        <SettingsToggle
          title="Auto-hide when idle"
          note="Tucks the puck into the edge when you're not using it."
          checked={settings.auto_hide_idle}
          onChange={() => toggleSetting("auto_hide_idle")}
        />
        <SettingsToggle
          title="Hide puck"
          note="Hide or show the puck with the shortcut below."
          checked={settings.hide_puck}
          onChange={() => toggleSetting("hide_puck")}
        />

        <div className="settings-start settings-shortcut">
          <div>
            <label className="settings-row-title" htmlFor="toggle-shortcut">
              Toggle shortcut
            </label>
            <div className="settings-row-note">Edit it or clear the field to disable it.</div>
            <input
              id="toggle-shortcut"
              className="settings-shortcut-input"
              type="text"
              value={shortcutDraft}
              placeholder="Disabled"
              onChange={(event) => setShortcutDraft(event.currentTarget.value)}
              onBlur={(event) => {
                const shortcut = event.currentTarget.value.trim();
                setShortcutDraft(shortcut);
                if (shortcut !== current.current.toggle_shortcut || shortcutStatus) {
                  save(() => ({ toggle_shortcut: shortcut }));
                }
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.currentTarget.blur();
              }}
            />
            {shortcutStatus && (
              <div className="settings-shortcut-error" role="alert">
                {shortcutStatus}
              </div>
            )}
          </div>
        </div>

        <div className="settings-locked">
          <p>
            <span className="settings-locked-title">Open the wheel when a file reaches the corner</span>
            <span className="settings-locked-note">This is how it works, so it stays on.</span>
          </p>
          <p>
            <span className="settings-locked-title">Save new files next to the original</span>
            <span className="settings-locked-note">Originals are never changed or moved.</span>
          </p>
        </div>

        <footer className="settings-privacy">
          Everything runs on this PC. No account, and no files are uploaded.
        </footer>
      </div>
    </section>
  );
}

function SettingsToggle({
  title,
  note,
  checked,
  onChange,
}: {
  title: string;
  note: string;
  checked: boolean;
  onChange: () => void;
}) {
  return (
    <div className="settings-start">
      <div>
        <div className="settings-row-title">{title}</div>
        <div className="settings-row-note">{note}</div>
      </div>
      <button
        className={`settings-toggle${checked ? " on" : ""}`}
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={title}
        onClick={onChange}
      >
        <span />
      </button>
    </div>
  );
}

async function readShortcutStatus(): Promise<string | null> {
  try {
    const status = await invoke<string | null>("get_shortcut_status");
    return typeof status === "string" && status.trim() ? status : null;
  } catch {
    return "Couldn't check the toggle shortcut.";
  }
}

function SlateMark() {
  return (
    <svg className="settings-mark" viewBox="0 0 32 32" aria-hidden="true">
      <path d="M13 4.9a11.5 11.5 0 0 1 6 0" />
      <path d="M21.8 6a11.5 11.5 0 0 1 4.2 4.2" />
      <path d="M27.1 13a11.5 11.5 0 0 1 0 6" />
      <path d="M26 21.8a11.5 11.5 0 0 1-4.2 4.2" />
      <path d="M19 27.1a11.5 11.5 0 0 1-6 0" />
      <path d="M10.3 26a11.5 11.5 0 0 1-4.3-4.2" />
      <path className="mark-yellow" d="M4.9 19a11.5 11.5 0 0 1 0-6" />
      <path d="M6 10.2a11.5 11.5 0 0 1 4.2-4.2" />
      <circle cx="16" cy="16" r="2.4" />
    </svg>
  );
}
