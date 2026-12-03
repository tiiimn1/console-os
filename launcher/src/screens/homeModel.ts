/** Focus movement on the home screen, free of any UI code. */
import type { Action } from "../input/actions";

export const FUNCTIONS = ["library", "settings", "power"] as const;
export type HomeFunction = (typeof FUNCTIONS)[number];

export interface HomeFocus {
  zone: "functions" | "games";
  func: number;
  game: number;
}

export const initialFocus: HomeFocus = { zone: "games", func: 0, game: 0 };

const clamp = (value: number, length: number) => Math.max(0, Math.min(value, length - 1));

/** Returns the same object when the action does not move anything. */
export function moveFocus(focus: HomeFocus, action: Action, gameCount: number): HomeFocus {
  const row = focus.zone === "games" ? "game" : "func";
  const length = focus.zone === "games" ? gameCount : FUNCTIONS.length;
  let next = focus;
  switch (action) {
    case "up":
      next = { ...focus, zone: "functions" };
      break;
    case "down":
      next = { ...focus, zone: "games" };
      break;
    case "left":
      next = { ...focus, [row]: clamp(focus[row] - 1, length) };
      break;
    case "right":
      next = { ...focus, [row]: clamp(focus[row] + 1, length) };
      break;
    case "back":
      next = { ...focus, zone: "games" };
      break;
    case "home":
      next = { ...focus, zone: "games", game: 0 };
      break;
  }
  const same = next.zone === focus.zone && next.func === focus.func && next.game === focus.game;
  return same ? focus : next;
}
