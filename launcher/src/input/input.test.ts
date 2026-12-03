import assert from "node:assert/strict";
import { test } from "node:test";
import type { InputEvent } from "./actions";
import { Dispatcher } from "./dispatcher";
import { actionForKey } from "./keyboard";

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
