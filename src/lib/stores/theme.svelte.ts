export type ThemePref = "dark" | "light" | "system";
export type Theme = "dark" | "light";

const KEY = "gitferrum-theme";

function savedPref(): ThemePref {
  const v = localStorage.getItem(KEY);
  return v === "light" || v === "system" ? v : "dark";
}

class ThemeStore {
  pref = $state<ThemePref>(savedPref());
  /** What the OS asks for (followed when `pref` is "system"). */
  system = $state<Theme>(window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark");
  resolved = $derived<Theme>(this.pref === "system" ? this.system : this.pref);

  constructor() {
    window.matchMedia?.("(prefers-color-scheme: light)").addEventListener?.("change", (e) => {
      this.system = e.matches ? "light" : "dark";
      this.apply();
    });
    this.apply();
  }

  set(pref: ThemePref) {
    this.pref = pref;
    localStorage.setItem(KEY, pref);
    this.apply();
  }

  /** Put the theme on <html>, where the CSS variables switch. */
  apply() {
    const theme = this.pref === "system" ? this.system : this.pref;
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.colorScheme = theme;
  }
}

export const themeStore = new ThemeStore();
