import assert from "node:assert/strict";
import { test } from "node:test";
import type { InputEvent } from "./actions";
import { Dispatcher } from "./dispatcher";
import { actionForKey, KeySuppression, SUPPRESS_MAX_MS } from "./keyboard";

const press = (action: InputEvent["action"], repeat = false): InputEvent => ({ action, repeat });

test("only the top scope receives input, and removing it restores the one below", () => {
  const dispatcher = new Dispatcher();
  const seen: string[] = [];
  dispatcher.push((e) => seen.push(`screen:${e.action}`));
  const closeOverlay = dispatcher.push((e) => seen.push(`overlay:${e.action}`));
  dispatcher.dispatch(press("confirm"));
  closeOverlay();
  dispatcher.dispatch(press("back"));
  assert.deepEqual(seen, ["overlay:confirm", "screen:back"]);
});

test("held buttons repeat directions only", () => {
  const dispatcher = new Dispatcher();
  const seen: string[] = [];
  dispatcher.push((e) => seen.push(e.action));
  dispatcher.dispatch(press("right", true));
  dispatcher.dispatch(press("confirm", true));
  dispatcher.dispatch(press("back", true));
  assert.deepEqual(seen, ["right"]);
});

test("keys map to actions", () => {
  assert.equal(actionForKey("ArrowLeft"), "left");
  assert.equal(actionForKey("Escape"), "back");
  assert.equal(actionForKey("x"), null);
  assert.equal(actionForKey("toString"), null);
});

test("a key held while a game ended is ignored until it is released", () => {
  const suppression = new KeySuppression();
  assert.equal(suppression.blocks("home", 0), false);
  suppression.suppress("home", 1000);
  assert.equal(suppression.blocks("home", 1500), true);
  assert.equal(suppression.blocks("confirm", 1500), false);
  suppression.released("home");
  assert.equal(suppression.blocks("home", 1600), false);
  // Without a key-up it ends on its own.
  suppression.suppress("home", 2000);
  assert.equal(suppression.blocks("home", 2000 + SUPPRESS_MAX_MS - 1), true);
  assert.equal(suppression.blocks("home", 2000 + SUPPRESS_MAX_MS), false);
});
