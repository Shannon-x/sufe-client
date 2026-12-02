import test from "node:test";
import assert from "node:assert/strict";
import {
  acceleratorFromEvent,
  formatAccelerator,
  hasStrongModifier,
} from "../src/utils/hotkey.ts";

const press = (over: Record<string, unknown>) => ({
  key: "s",
  code: "KeyS",
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...over,
});

test("recording waits for a main key and lists modifiers in a stable order", () => {
  assert.equal(acceleratorFromEvent(press({ key: "Control", code: "ControlLeft", ctrlKey: true })), null);
  assert.equal(acceleratorFromEvent(press({ key: "Shift", code: "ShiftLeft", shiftKey: true })), null);
  assert.equal(
    acceleratorFromEvent(press({ ctrlKey: true, altKey: true })),
    "Control+Alt+KeyS",
  );
  assert.equal(
    acceleratorFromEvent(press({ metaKey: true, shiftKey: true, ctrlKey: true, key: "1", code: "Digit1" })),
    "Control+Shift+Super+Digit1",
  );
  assert.equal(acceleratorFromEvent(press({ code: "" })), null);
});

test("a shortcut needs Ctrl, Alt or Cmd/Win so typing is never captured", () => {
  assert.equal(hasStrongModifier("KeyS"), false);
  assert.equal(hasStrongModifier("Shift+KeyS"), false);
  assert.equal(hasStrongModifier("F9"), false);
  assert.equal(hasStrongModifier("Control+KeyS"), true);
  assert.equal(hasStrongModifier("shift+alt+F9"), true);
  assert.equal(hasStrongModifier("super+Space"), true);
  // A key whose own name looks like a modifier does not count as one.
  assert.equal(hasStrongModifier("Shift+Alt"), false);
});

test("stored accelerators are shown the way the keyboard labels them", () => {
  assert.equal(formatAccelerator("shift+control+alt+KeyS"), "Shift + Ctrl + Alt + S");
  assert.equal(formatAccelerator("control+Digit1"), "Ctrl + 1");
  assert.equal(formatAccelerator("super+alt+Space"), "Win + Alt + 空格");
  assert.equal(formatAccelerator("super+alt+Space", true), "Cmd + Option + 空格");
  assert.equal(formatAccelerator("control+F12"), "Ctrl + F12");
  assert.equal(formatAccelerator("alt+ArrowUp"), "Alt + ↑");
  assert.equal(formatAccelerator("control+Numpad5"), "Ctrl + 小键盘 5");
  assert.equal(formatAccelerator("control+PageDown"), "Ctrl + PageDown");
});
