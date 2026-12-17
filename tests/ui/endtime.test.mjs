// The end time editor's rules, with no page: reading an end time or a length,
// checking it, midnight, and the word a row shows.
// Run: node --test tests/ui/endtime.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseClock, nextClock, lengthFromEnd, lengthFromText, toSave, marker, checkPlay } from "../../ui/endtime.js";

// Local times, so the tests read the same in any time zone.
const at = (h, m, s = 0, ms = 0, day = 17) => new Date(2026, 11, day, h, m, s, ms).getTime();

test("clock times read in the operator's local time", () => {
  assert.equal(parseClock("18:00:09"), 18 * 3600 + 9);
  assert.equal(parseClock("18:00"), 18 * 3600);
  assert.equal(parseClock(" 7:05:30.5 "), 7 * 3600 + 5 * 60 + 30.5);
  assert.equal(parseClock("18.00"), 18 * 3600);
  for (const bad of ["", "18", "24:00", "18:60", "18:00:61", "six", "18:00:09 pm"]) assert.ok(Number.isNaN(parseClock(bad)), bad);
  assert.equal(nextClock(at(17, 58, 25), parseClock("18:00:09")).end, at(18, 0, 9));
});

test("an end earlier than the natural end trims the item", () => {
  // The row a customer showed: 17:58:25 to 18:00:09, cut to end at 17:59:30.
  const r = lengthFromEnd(at(17, 58, 25), "17:59:30");
  assert.deepEqual(r, { play_ms: 65_000 });
});

test("an end later than the natural end extends the item", () => {
  assert.deepEqual(lengthFromEnd(at(17, 58, 25), "18:05:00"), { play_ms: 395_000 });
});

test("a start with a fraction of a second gives a length to the millisecond", () => {
  assert.deepEqual(lengthFromEnd(at(17, 58, 25, 400), "17:59:00"), { play_ms: 34_600 });
});

test("an end past midnight is on the next day", () => {
  assert.deepEqual(lengthFromEnd(at(23, 59, 0), "00:01:30"), { play_ms: 150_000 });
  // At 23:00 an end of 01:00 is two hours later, not twenty two hours earlier.
  assert.deepEqual(lengthFromEnd(at(23, 0, 0), "01:00:00"), { play_ms: 2 * 3600_000 });
});

test("an end at or before the start is refused with a plain reason", () => {
  const same = lengthFromEnd(at(17, 58, 25), "17:58:25", "17:58:25");
  assert.match(same.error, /after this item's start at 17:58:25/);
  const before = lengthFromEnd(at(17, 58, 25), "17:50:00", "17:58:25");
  assert.match(before.error, /after this item's start/);
  assert.equal(before.play_ms, undefined);
});

test("a trim has to leave at least one second", () => {
  assert.match(lengthFromEnd(at(17, 58, 25, 500), "17:58:26").error, /at least 1 second/);
  assert.deepEqual(lengthFromEnd(at(17, 58, 25), "17:58:26"), { play_ms: 1000 });
  assert.match(lengthFromText("0.5").error, /at least 1 second/);
  assert.match(checkPlay(25 * 3600_000), /at most 24 hours/);
});

test("bad text and a missing start say what to do next", () => {
  assert.match(lengthFromEnd(at(17, 0), "soon").error, /clock time, such as 18:00:09/);
  assert.match(lengthFromEnd(undefined, "18:00").error, /play length instead/);
  assert.match(lengthFromText("").error, /Reset/);
  assert.match(lengthFromText("1:3x").error, /minutes and seconds/);
});

test("the play length field takes minutes and seconds", () => {
  assert.deepEqual(lengthFromText("1:43"), { play_ms: 103_000 });
  assert.deepEqual(lengthFromText("90"), { play_ms: 90_000 });
  assert.deepEqual(lengthFromText("1:02:03.5"), { play_ms: 3_723_500 });
});

test("a length equal to the natural one saves as the natural end", () => {
  assert.equal(toSave(103_000, 103_000), 0);
  assert.equal(toSave(65_000, 103_000), 65_000);
  assert.equal(toSave(65_000, null), 65_000, "unknown natural length keeps what was set");
});

test("rows with a custom end say trimmed or extended", () => {
  assert.equal(marker({ play_ms: 0, natural_ms: 103_000 }), null);
  assert.equal(marker({ natural_ms: 103_000 }), null);
  assert.equal(marker({ play_ms: 65_000, natural_ms: 103_000 }).word, "trimmed");
  const ext = marker({ play_ms: 300_000, natural_ms: 103_000 });
  assert.equal(ext.word, "extended");
  assert.match(ext.tip, /plays again/);
  assert.equal(marker({ play_ms: 5000, natural_ms: null }).word, "custom end");
});
