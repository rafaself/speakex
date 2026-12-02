export type Theme = "light" | "dark";

const storageKey = "speakex.theme";

export function readTheme(): Theme {
  try {
    return localStorage.getItem(storageKey) === "light" ? "light" : "dark";
  } catch {
    return "dark";
  }
}

export function saveTheme(theme: Theme) {
  try {
    localStorage.setItem(storageKey, theme);
  } catch {
    // Apply the theme for this session if the WebView disallows persistent storage.
  }
}
