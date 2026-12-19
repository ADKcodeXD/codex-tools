import assert from "node:assert/strict";
import test from "node:test";
import { assignEnvironment, editEnvironment, indexEnvironments } from "../src/utils/accountEnvironments.ts";

const groups = [
  { id: "a", name: "A", port: 18081, exitIp: "192.0.2.1", remark: "", accountKeys: ["one", "two"] },
  { id: "b", name: "B", port: 18082, exitIp: "192.0.2.2", remark: "", accountKeys: ["three"] },
];

test("moving an account keeps its group exclusive and preserves the others", () => {
  const moved = assignEnvironment(groups, "one", "b");
  assert.deepEqual(moved.map((g) => g.accountKeys), [["two"], ["three", "one"]]);
  assert.equal(indexEnvironments(moved).get("one")?.port, 18082);
  assert.equal(indexEnvironments(moved).get("two")?.port, 18081);
  assert.equal(indexEnvironments(assignEnvironment(moved, "one", "")).has("one"), false);
  assert.equal(indexEnvironments(groups).get("one")?.port, 18081);
});

test("editing the endpoint invalidates the IP pin, renaming does not", () => {
  assert.equal(editEnvironment(groups[0], { port: 18083 }).exitIp, null);
  assert.equal(editEnvironment(groups[0], { name: "Office" }).exitIp, groups[0].exitIp);
});
