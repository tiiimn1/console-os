import assert from "node:assert/strict";
import { test } from "node:test";
import { criticalLines } from "./logLines";

test("picks the last critical line and its detail line", () => {
  const tail = [
    "[Debug] <Critical> assert.cpp:30 assert_fail_debug_msg: Assertion Failed!",
    "old detail",
    "[Render.Vulkan] <Info> compiling",
    "[Debug] <Critical> assert.cpp:30 assert_fail_debug_msg: Assertion Failed!",
    "Unreachable code",
  ];
  assert.deepEqual(criticalLines(tail), tail.slice(3));
  assert.deepEqual(criticalLines(["[Lib] <Error> x"]), []);
  assert.deepEqual(criticalLines(["[Loader] <Critical> last"]), ["[Loader] <Critical> last"]);
});
