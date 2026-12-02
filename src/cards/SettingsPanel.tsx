import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { dismiss } from "../lib/ipc";

type Corner = "top_left" | "top_right" | "bottom_left" | "bottom_right";

type Settings = {
  corner: Corner;
  start_with_windows: boolean;
};

const DEFAULT_SETTINGS: Settings = {
  corner: "bottom_right",
  start_with_windows: true,
};

const CORNERS: { id: Corner; label: string }[] = [
  { id: "top_left", label: "Top left" },
  { id: "top_right", label: "Top right" },
  { id: "bottom_left", label: "Bottom left" },
  { id: "bottom_right", label: "Bottom right" },
];

export function SettingsPanel() {
  const [settings, setSettings] = useState(DEFAULT_SETTINGS);

  useEffect(() => {
    let active = true;
    void invoke<Settings>("get_settings")
      .then((value) => {
        if (active) setSettings(value);
      })
      .catch((error: unknown) => console.error("Couldn't load settings", error));
    return () => {
      active = false;
    };
  }, []);

  const pickCorner = async (corner: Corner) => {
    try {
      const updated = await invoke<Settings>("pick_corner", { corner });
      setSettings(updated);
    } catch (error) {
      console.error("Couldn't change the puck corner", error);
    }
  };

  const toggleStartWithWindows = async () => {
    const next = { ...settings, start_with_windows: !settings.start_with_windows };
    try {
      const updated = await invoke<Settings>("set_settings", { settings: next });
      setSettings(updated);
    } catch (error) {
      console.error("Couldn't update Start with Windows", error);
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
          onClick={() => void toggleStartWithWindows()}
        >
          <span />
        </button>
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
