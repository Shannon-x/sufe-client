import { test } from "node:test";
import assert from "node:assert/strict";
import { nodeRoute } from "../src/utils/groupSelection.ts";

test("a nested route changes only the required selectors and terminates on cycles", () => {
  const primary = {
    name: "Primary",
    type: "Selector",
    now: "JP",
    all: ["Round robin", "Asia"],
  };
  const roundRobin = {
    name: "Round robin",
    type: "LoadBalance",
    all: ["Tokyo"],
  };
  const asia = { name: "Asia", type: "URLTest", all: ["Primary", "JP"] };
  const japan = { name: "JP", type: "Fallback", all: ["Osaka", "Tokyo"] };
  const unrelated = { name: "Media", type: "Selector", all: ["Paris"] };
  const groups = [primary, roundRobin, asia, japan, unrelated];
  assert.deepEqual(
    nodeRoute(primary, groups, "Tokyo")?.map(({ group, member }) => [
      group.name,
      member,
    ]),
    [
      ["JP", "Tokyo"],
      ["Asia", "JP"],
      ["Primary", "Asia"],
    ],
  );
  assert.equal(nodeRoute(primary, groups, "Paris"), null);
});
