import type { Action, InputEvent } from "./actions";

/** Fastest rate at which a held key moves the focus. */
export const KEY_REPEAT_MS = 90;

const keys: Record<string, Action> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  Enter: "confirm",
  " ": "confirm",
  Escape: "back",
  Backspace: "back",
  Tab: "options",
  Home: "home",
  h: "home",
  H: "home",
};

export function actionForKey(key: string): Action | null {
  return Object.prototype.hasOwnProperty.call(keys, key) ? keys[key] : null;
}

export function attachKeyboard(target: Window, emit: (event: InputEvent) => void): () => void {
  let lastRepeat = 0;
  const onKeyDown = (e: KeyboardEvent) => {
    // Leave shortcuts such as the browser's reload alone.
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const action = actionForKey(e.key);
    if (!action) return;
    e.preventDefault();
    if (e.repeat) {
      if (e.timeStamp - lastRepeat < KEY_REPEAT_MS) return;
      lastRepeat = e.timeStamp;
    }
    emit({ action, repeat: e.repeat });
  };
  target.addEventListener("keydown", onKeyDown);
  return () => target.removeEventListener("keydown", onKeyDown);
}
