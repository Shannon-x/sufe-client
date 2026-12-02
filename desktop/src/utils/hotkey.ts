// Helpers for recording and displaying global shortcuts. Kept free of DOM
// and framework imports so the logic can be unit-tested directly.

export interface KeyPress {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph"]);

/// Turn a key press into the accelerator string the native side registers
/// (`Control+Alt+KeyS`). Returns `null` while only modifiers are held, so a
/// recorder can keep waiting for the main key.
export function acceleratorFromEvent(event: KeyPress): string | null {
  if (MODIFIER_KEYS.has(event.key) || !event.code) return null;
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Control");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Super");
  parts.push(event.code);
  return parts.join("+");
}

/// A global shortcut must not swallow ordinary typing: require Ctrl, Alt or
/// the Cmd/Win key. Mirrors the check on the native side.
export function hasStrongModifier(accelerator: string): boolean {
  return accelerator
    .split("+")
    .slice(0, -1)
    .some((part) => ["control", "alt", "super"].includes(part.toLowerCase()));
}

const KEY_LABELS: Record<string, string> = {
  enter: "Enter",
  escape: "Esc",
  backspace: "Backspace",
  tab: "Tab",
  arrowup: "↑",
  arrowdown: "↓",
  arrowleft: "←",
  arrowright: "→",
  backquote: "`",
  minus: "-",
  equal: "=",
  bracketleft: "[",
  bracketright: "]",
  backslash: "\\",
  semicolon: ";",
  quote: "'",
  comma: ",",
  period: ".",
  slash: "/",
};

/// Human-readable form of a stored accelerator (`control+alt+KeyS` becomes
/// `Ctrl + Alt + S`). Modifier names follow the platform's keyboard.
export function formatAccelerator(accelerator: string, mac = false, locale = "zh-CN"): string {
  return accelerator
    .split("+")
    .map((part) => {
      const lower = part.trim().toLowerCase();
      if (lower === "control" || lower === "ctrl") return "Ctrl";
      if (lower === "alt" || lower === "option") return mac ? "Option" : "Alt";
      if (lower === "shift") return "Shift";
      if (lower === "super" || lower === "command" || lower === "cmd")
        return mac ? "Cmd" : "Win";
      if (/^key[a-z]$/.test(lower)) return lower.slice(3).toUpperCase();
      if (/^digit\d$/.test(lower)) return lower.slice(5);
      if (lower === "space") return locale === "en-US" ? "Space" : "空格";
      if (/^numpad\d$/.test(lower)) return (locale === "en-US" ? "Numpad " : "小键盘 ") + lower.slice(6);
      if (/^f\d{1,2}$/.test(lower)) return lower.toUpperCase();
      return KEY_LABELS[lower] ?? part.trim();
    })
    .join(" + ");
}
