import { createContext, useContext, useState, type ReactNode } from "react";

const storageKey = "wire.autoLoadMedia";
const MediaPreference = createContext<{
  autoLoad: boolean;
  change: (on: boolean) => void;
} | null>(null);

function usePreference() {
  const preference = useContext(MediaPreference);
  if (!preference) throw new Error("Missing media preference provider");
  return preference;
}

export function MediaPreferenceProvider({ children }: { children: ReactNode }) {
  const [autoLoad, setAutoLoad] = useState(() => {
    try {
      return localStorage.getItem(storageKey) !== "off";
    } catch {
      return true;
    }
  });
  function change(on: boolean) {
    setAutoLoad(on);
    try {
      localStorage.setItem(storageKey, on ? "on" : "off");
    } catch {
      // The choice still applies for this session when storage is unavailable.
    }
  }
  return (
    <MediaPreference.Provider value={{ autoLoad, change }}>
      {children}
    </MediaPreference.Provider>
  );
}

export function useAutoLoadMedia() {
  return usePreference().autoLoad;
}

export function AutoLoadMediaSwitch() {
  const { autoLoad, change } = usePreference();
  return (
    <label
      className="mediaPreference"
      title="Automatically load publisher media in story and channel previews"
    >
      <input
        type="checkbox"
        role="switch"
        checked={autoLoad}
        onChange={(e) => change(e.target.checked)}
      />
      <span className="mediaTrack" aria-hidden="true" />
      Auto-load media
    </label>
  );
}
