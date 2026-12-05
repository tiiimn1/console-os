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

/** Longest a suppression lasts if the key-up never arrives. */
export const SUPPRESS_MAX_MS = 10_000;

/**
 * Keys held across a moment when the launcher was not listening. Holding
 * Home ends a game after 2 s; the key is often still down when the launcher
 * has the screen again, and its repeats would then count as "home" (jump to
 * the first game). Such an action is ignored until its key is released.
 */
export class KeySuppression {
  private until = new Map<Action, number>();

  suppress(action: Action, now: number): void {
    this.until.set(action, now + SUPPRESS_MAX_MS);
  }

  /** True when this key-down must be ignored. */
  blocks(action: Action, now: number): boolean {
    const until = this.until.get(action);
    if (until === undefined) return false;
    if (now < until) return true;
    this.until.delete(action);
    return false;
  }

  released(action: Action): void {
    this.until.delete(action);
  }
}

const suppression = new KeySuppression();

/** Ignore `action` from the keyboard until its key is released. */
export function suppressUntilReleased(action: Action): void {
  suppression.suppress(action, performance.now());
}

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
    if (suppression.blocks(action, performance.now())) return;
    if (e.repeat) {
      if (e.timeStamp - lastRepeat < KEY_REPEAT_MS) return;
      lastRepeat = e.timeStamp;
    }
    emit({ action, repeat: e.repeat });
  };
  const onKeyUp = (e: KeyboardEvent) => {
    const action = actionForKey(e.key);
    if (action) suppression.released(action);
  };
  target.addEventListener("keydown", onKeyDown);
  target.addEventListener("keyup", onKeyUp);
  return () => {
    target.removeEventListener("keydown", onKeyDown);
    target.removeEventListener("keyup", onKeyUp);
  };
}
