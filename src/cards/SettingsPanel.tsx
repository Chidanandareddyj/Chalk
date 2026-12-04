import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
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

export function SettingsPanel() {
  const [settings, setSettings] = useState(DEFAULT_SETTINGS);
  const [shortcutDraft, setShortcutDraft] = useState(DEFAULT_SETTINGS.toggle_shortcut);
  const [shortcutStatus, setShortcutStatus] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void invoke<SettingsPayload>("get_settings")
      .then((value) => {
        if (active) {
          setSettings(value);
          setShortcutDraft(value.toggle_shortcut);
        }
      })
      .catch((error: unknown) => console.error("Couldn't load settings", error));
    void readShortcutStatus().then((status) => {
      if (active) setShortcutStatus(status);
    });
    const unlistenSettings = onUiSettings((updated) => {
      if (active) {
        setSettings(updated);
        setShortcutDraft(updated.toggle_shortcut);
      }
    });
    return () => {
      active = false;
      void unlistenSettings.then((unlisten) => unlisten());
    };
  }, []);

  const saveSettings = async (next: SettingsPayload, message: string) => {
    try {
      return await invoke<SettingsPayload>("set_settings", { settings: next });
    } catch (error) {
      console.error(message, error);
      return null;
    }
  };

  const pickCorner = async (corner: Corner) => {
    const updated = await invoke<SettingsPayload>("pick_corner", { corner }).catch(
      (error: unknown) => {
        console.error("Couldn't change the puck corner", error);
        return null;
      },
    );
    if (updated) setSettings(updated);
  };

  const toggleSetting = async (
    key: "start_with_windows" | "auto_hide_idle" | "hide_puck",
  ) => {
    const updated = await saveSettings(
      { ...settings, [key]: !settings[key] },
      `Couldn't update ${key}`,
    );
    if (updated) setSettings(updated);
  };

  const saveShortcut = async (shortcut: string) => {
    if (shortcut === settings.toggle_shortcut) return;
    const updated = await invoke<SettingsPayload>("set_settings", {
      settings: { ...settings, toggle_shortcut: shortcut },
    }).catch((error: unknown) => {
      setShortcutStatus(
        typeof error === "string" && error.trim()
          ? error
          : error instanceof Error && error.message
            ? error.message
            : "Couldn't update the toggle shortcut.",
      );
      return null;
    });
    if (updated) {
      setSettings(updated);
      setShortcutDraft(updated.toggle_shortcut);
      setShortcutStatus(await readShortcutStatus());
    }
  };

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

      <div className="settings-label">Which corner</div>
      <div className="settings-corners">
        {CORNERS.map(({ id, label }) => (
          <button
            className={`corner-option${settings.corner === id ? " selected" : ""}`}
            type="button"
            aria-pressed={settings.corner === id}
            key={id}
            onClick={() => void pickCorner(id)}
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

      <div className="settings-start">
        <div>
          <div className="settings-row-title">Start with Windows</div>
          <div className="settings-row-note">Rests in the corner when you sign in.</div>
        </div>
        <button
          className={`settings-toggle${settings.start_with_windows ? " on" : ""}`}
          type="button"
          role="switch"
          aria-checked={settings.start_with_windows}
          aria-label="Start with Windows"
          onClick={() => void toggleSetting("start_with_windows")}
        >
          <span />
        </button>
      </div>

      <SettingsToggle
        title="Auto-hide when idle"
        note="Tucks the puck into the edge when you're not using it."
        checked={settings.auto_hide_idle}
        onChange={() => void toggleSetting("auto_hide_idle")}
      />
      <SettingsToggle
        title="Hide puck"
        note="Hide or show the puck with the shortcut below."
        checked={settings.hide_puck}
        onChange={() => void toggleSetting("hide_puck")}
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
            onBlur={(event) => void saveShortcut(event.currentTarget.value)}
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
  } catch (error: unknown) {
    if (error instanceof Error && error.message) return error.message;
    if (typeof error === "string" && error.trim()) return error;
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
