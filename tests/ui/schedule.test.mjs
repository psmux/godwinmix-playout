// The panel's schedule pieces that need no page: the status words and the
// rule that rows are written only when the times move. Run: node --test tests/ui/schedule.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { chipText, applyTimes } from "../../ui/schedule.js";

test("the status button says what the schedule is doing", () => {
  assert.equal(chipText(null).text, "Schedule");
  assert.equal(chipText({ active: false, problem: "bad start" }).tip, "bad start");
  assert.equal(chipText({ active: true, status: "waiting", next_start: "18:00:00" }).text, "Starts 18:00");
  assert.equal(chipText({ active: true, status: "running", ends: "19:00:00" }).text, "On time");
  assert.equal(chipText({ active: true, status: "late", late_ms: 3200 }).text, "Late 3s");
  assert.equal(chipText({ active: true, status: "late", late_ms: -3200 }).text, "Early 3s", "late_ms is negative when the list is ahead");
  assert.match(chipText({ active: true, status: "manual" }).tip, /play/);
  const early = chipText({ active: true, status: "off", next_start: "18:00:00" });
  assert.equal(early.text, "Starts 18:00", "a schedule that is on never reads as off");
  assert.notEqual(early.cls, "off");
});

test("rows are written once per new set of times, and cleared when the schedule goes", () => {
  const writes = [];
  const rows = new Map([["a", { setTimes: (t) => writes.push(["a", t && t.start]) }], ["b", { setTimes: (t) => writes.push(["b", t && t.start]) }]]);
  const st = { schedule: { active: true, version: 7, items: [{ id: "a", start: "18:00:00", end: "18:01:00" }, { id: "b", start: "18:01:00", end: "18:02:00" }] } };
  let v = applyTimes(rows, st, undefined);
  assert.equal(v, 7);
  assert.deepEqual(writes, [["a", "18:00:00"], ["b", "18:01:00"]]);
  v = applyTimes(rows, st, v);
  assert.equal(writes.length, 2, "the same version touches nothing");
  v = applyTimes(rows, { schedule: null }, v);
  assert.equal(v, null);
  assert.deepEqual(writes.slice(2), [["a", null], ["b", null]]);
});
