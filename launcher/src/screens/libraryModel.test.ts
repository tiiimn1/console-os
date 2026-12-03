import assert from "node:assert/strict";
import { test } from "node:test";
import { COLUMNS, moveLibraryFocus, settleFocus } from "./libraryModel";

const counts = { usb: 2, installed: COLUMNS + 2 };

test("the grid moves by rows and does not wrap at the sides", () => {
  const start = { zone: "installed" as const, index: 0 };
  assert.equal(moveLibraryFocus(start, "left", counts), start);
  const rowEnd = { zone: "installed" as const, index: COLUMNS - 1 };
  assert.equal(moveLibraryFocus(rowEnd, "right", counts), rowEnd);
  assert.deepEqual(moveLibraryFocus(start, "down", counts), { zone: "installed", index: COLUMNS });
  assert.deepEqual(moveLibraryFocus({ zone: "installed", index: COLUMNS }, "up", counts), start);
});

test("down from a column above a short last row lands on its last tile", () => {
  const focus = { zone: "installed" as const, index: 4 };
  assert.deepEqual(moveLibraryFocus(focus, "down", counts), { zone: "installed", index: COLUMNS + 1 });
});

test("up from the first grid row reaches the USB row", () => {
  assert.deepEqual(moveLibraryFocus({ zone: "installed", index: 3 }, "up", counts), { zone: "usb", index: 1 });
  assert.deepEqual(moveLibraryFocus({ zone: "usb", index: 1 }, "down", counts), { zone: "installed", index: 1 });
  const noUsb = { usb: 0, installed: 3 };
  const top = { zone: "installed" as const, index: 1 };
  assert.equal(moveLibraryFocus(top, "up", noUsb), top);
});

test("focus leaves a zone that empties", () => {
  assert.deepEqual(settleFocus({ zone: "usb", index: 1 }, { usb: 0, installed: 3 }), { zone: "installed", index: 0 });
  assert.deepEqual(settleFocus({ zone: "installed", index: 5 }, { usb: 0, installed: 3 }), { zone: "installed", index: 2 });
  assert.deepEqual(settleFocus({ zone: "installed", index: 0 }, { usb: 2, installed: 0 }), { zone: "usb", index: 0 });
  const same = { zone: "installed" as const, index: 0 };
  assert.equal(settleFocus(same, { usb: 0, installed: 0 }), same);
});
