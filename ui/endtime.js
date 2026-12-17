// An item's end time and play length, without a page: reading what an
// operator typed, checking it, and the word a row shows for a custom end.
// Run its tests with: node --test tests/ui/endtime.test.mjs
//
// The list keeps a play length, not a clock time, so an item that moves keeps
// how long it plays and every item after it shifts. An end time is turned
// into a length from the item's start as the panel shows it.

import { fmt, parseTime } from "./util.js";

export const MIN_PLAY_MS = 1000;
export const MAX_PLAY_MS = 24 * 3600 * 1000;
/** An end this far past the start, reached only by going past midnight, is
 * taken as a time before the start typed by mistake. */
const WRAP_LIMIT_MS = 12 * 3600 * 1000;

/** "18:00", "18:00:09", "18:00:09.5" -> seconds into the day, or NaN. */
export function parseClock(text) {
  const m = /^\s*(\d{1,2})[:.](\d{2})(?::(\d{2})(\.\d+)?)?\s*$/.exec(String(text ?? ""));
  if (!m) return NaN;
  const [hh, mm, ss] = [Number(m[1]), Number(m[2]), Number(m[3] || 0)];
  if (hh > 23 || mm > 59 || ss > 59) return NaN;
  return hh * 3600 + mm * 60 + ss + Number(m[4] || 0);
}

/** The first instant at or after `startMs` whose local clock reads `secs`
 * into the day, and whether it is on the next day. */
export function nextClock(startMs, secs) {
  const d = new Date(startMs);
  const at = (day) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + day, 0, 0, 0, Math.round(secs * 1000)).getTime();
  const same = at(0);
  return same > startMs ? { end: same, wrapped: false } : { end: at(1), wrapped: true };
}

/** Whether `play_ms` is a length an item can play for. An error text or "". */
export function checkPlay(playMs) {
  if (!Number.isFinite(playMs)) return "Write the length as minutes and seconds, such as 1:30 or 90.";
  if (playMs < MIN_PLAY_MS) return "An item has to play for at least 1 second.";
  if (playMs > MAX_PLAY_MS) return "An item can play for at most 24 hours.";
  return "";
}

/** The play length an end time gives, for an item starting at `startMs`:
 * `{ play_ms }` or `{ error }`. Past midnight is the next day. */
export function lengthFromEnd(startMs, text, startText = "") {
  const secs = parseClock(text);
  if (!Number.isFinite(startMs)) return { error: "This item has no start time yet. Set its play length instead." };
  if (Number.isNaN(secs)) return { error: "Write the end as a clock time, such as 18:00:09." };
  const { end, wrapped } = nextClock(startMs, secs);
  const play = end - startMs;
  if (wrapped && play > WRAP_LIMIT_MS) {
    const at = startText ? ` at ${startText}` : "";
    return { error: `The end has to be after this item's start${at}.` };
  }
  const error = checkPlay(play);
  return error ? { error } : { play_ms: play };
}

/** The play length typed in the length field: `{ play_ms }` or `{ error }`. */
export function lengthFromText(text) {
  if (!String(text ?? "").trim()) return { error: "Write a length, such as 1:30, or press Reset for the natural end." };
  const play = parseTime(text);
  const error = checkPlay(play);
  return error ? { error } : { play_ms: play };
}

/** What to save: zero when the length is the item's natural one. */
export function toSave(playMs, naturalMs) {
  return naturalMs != null && Math.abs(playMs - naturalMs) < 1 ? 0 : Math.round(playMs);
}

/** "trimmed", "extended" or "custom" for an item with its own end, with a tip. */
export function marker(it) {
  if (!it || !(it.play_ms > 0)) return null;
  const n = it.natural_ms;
  const was = n != null ? ` Its natural length is ${fmt(n, true)}.` : "";
  const tip = `Plays for ${fmt(it.play_ms, true)}.${was} Press E or click the end time to change or reset it.`;
  if (n == null) return { word: "custom end", cls: "custom", tip };
  if (it.play_ms < n) return { word: "trimmed", cls: "trimmed", tip };
  if (it.play_ms > n) return { word: "extended", cls: "extended", tip: `${tip} The file plays again until then.` };
  return null;
}
