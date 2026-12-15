// Run with: node --test tests/ui
// The picture boxes in the panel ask for a thumbnail once per item. These
// tests pin down when they ask, using a fake model in place of the mixer.

import test from "node:test";
import assert from "node:assert/strict";
import { Thumbs, askable, picKey } from "../../ui/thumbs.js";

function fakeModel(answer) {
  const calls = [];
  return {
    calls,
    subscribe() { return () => {}; },
    tool(name, args) { calls.push([name, args]); return Promise.resolve(answer(args)); },
  };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

// What row.js picture() and now.js thumb() do with the key.
function box(thumbs) {
  const b = { key: null, src: null };
  b.show = (it) => {
    const key = picKey(it);
    if (b.key === key) return;
    b.key = key;
    thumbs.want(it, (uri) => { if (b.key === key) b.src = uri; });
  };
  return b;
}

const uploaded = { id: "a", path: "C:/media/clip1.mp4", in_ms: 0, kind: null, probed: false };
const probed = { ...uploaded, kind: "video", probed: true, codec: "H.264" };

test("an item still being probed is not askable, and its key changes when the probe lands", () => {
  assert.equal(askable(uploaded), false);
  assert.equal(askable(probed), true);
  assert.notEqual(picKey(uploaded), picKey(probed));
  assert.equal(askable({ ...probed, kind: "audio" }), false);
  assert.equal(askable({ ...probed, error: "no decoder" }), false);
});

test("a box that first saw a file before its probe asks for the picture once the probe lands", async () => {
  const m = fakeModel(() => ({ ready: true, uri: "data:image/jpeg;base64,AAAA" }));
  const t = new Thumbs(m);
  const b = box(t);
  b.show(uploaded);
  await settle();
  assert.equal(m.calls.length, 0, "nothing to ask for before the probe");
  b.show(uploaded);
  b.show(probed);
  await settle();
  assert.equal(m.calls.length, 1);
  assert.equal(b.src, "data:image/jpeg;base64,AAAA");
  b.show(probed);
  await settle();
  assert.equal(m.calls.length, 1, "a shown picture is not asked for again");
});

test("an answer that is ready with no picture is not asked again", async () => {
  const m = fakeModel(() => ({ ready: true, uri: "" }));
  const still = { ...probed, id: "b", path: "C:/media/broken.mp4" };
  const t = new Thumbs(m);
  t.want(still, () => {});
  await settle(); await settle();
  t.seen({ thumbs_made: 1 });
  t.want(still, () => {});
  await settle();
  assert.equal(m.calls.length, 1);
  assert.equal(t.waiting.size, 0);
});
