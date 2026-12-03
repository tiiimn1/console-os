import assert from "node:assert/strict";
import { test } from "node:test";
import { initialFocus, moveFocus } from "./homeModel";

test("the game row does not wrap", () => {
  assert.equal(moveFocus(initialFocus, "left", 3), initialFocus);
  const last = { ...initialFocus, game: 2 };
  assert.equal(moveFocus(last, "right", 3), last);
});

test("up and down switch rows and remember the position in each", () => {
  let focus = moveFocus(initialFocus, "right", 3);
  focus = moveFocus(focus, "up", 3);
  focus = moveFocus(focus, "right", 3);
  assert.deepEqual(focus, { zone: "functions", func: 1, game: 1 });
  focus = moveFocus(focus, "down", 3);
  assert.deepEqual(focus, { zone: "games", func: 1, game: 1 });
});

test("home returns to the first game", () => {
  const focus = moveFocus({ zone: "functions", func: 2, game: 2 }, "home", 3);
  assert.deepEqual(focus, { zone: "games", func: 2, game: 0 });
});
