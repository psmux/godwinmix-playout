// Thumbnails, asked for through the `thumbnail` tool and kept in memory.
// A row asks only when it scrolls into view. When the plugin has not made a
// picture yet it answers ready:false, and the ask is repeated once
// `thumbs_made` in the state answer has grown.

const cache = new Map();
const WIDTH = 240;

// A Windows path arrives with either separator: the list keeps forward
// slashes and media.list answers with backslashes. One key for both.
const slash = (p) => String(p || "").replace(/\\/g, "/");
const keyOf = (it) => `${slash(it.path)}|${it.in_ms || 0}`;
export const cached = (it) => cache.get(keyOf(it)) || null;
/** A picture already made for this file from its start, for the library. */
export const cachedPath = (path) => cache.get(`${slash(path)}|0`) || null;

/** Whether the plugin can make a picture for this item yet. An item still
 * being probed has no kind; it becomes askable once the probe lands. */
export const askable = (it) => !!it && !it.error && it.kind != null && it.kind !== "audio";

/** What a picture box shows. It changes when the item becomes askable, so a
 * box that met the item before its probe asks again after it. */
export const picKey = (it) => `${keyOf(it)}|${askable(it) ? 1 : 0}`;

export class Thumbs {
  constructor(model) {
    this.model = model;
    this.queue = [];
    this.waiting = new Map();
    this.active = 0;
    this.made = -1;
    this.dead = new Set();
    this.off = model.subscribe((m) => this.seen(m.st));
  }

  destroy() { this.off(); this.queue = []; this.waiting.clear(); }

  /** Call back with a data URI now or later. Returns a cancel function. */
  want(it, cb) {
    const key = keyOf(it);
    if (cache.has(key)) { cb(cache.get(key)); return () => {}; }
    if (this.dead.has(key) || !askable(it)) return () => {};
    const job = { key, id: it.id, cb };
    this.queue.push(job);
    this.pump();
    return () => { job.cb = null; };
  }

  seen(st) {
    if (!st) return;
    if (st.thumbs_made === this.made) return this.retry(false);
    const grew = st.thumbs_made > this.made && this.made >= 0;
    this.made = st.thumbs_made;
    this.retry(grew);
  }

  /** Ask again when the count grew, and anyway every 4 seconds, up to 8 times. */
  retry(grew) {
    const now = performance.now();
    const stale = now - (this.last || 0) > 4000;
    if (this.waiting.size && (grew || stale)) {
      this.last = now;
      for (const [k, job] of this.waiting) if ((job.tries = (job.tries || 0) + 1) > 8) this.waiting.delete(k);
      this.queue.push(...this.waiting.values());
      this.waiting.clear();
      this.pump();
    }
  }

  pump() {
    while (this.active < 2 && this.queue.length) {
      const job = this.queue.shift();
      if (!job.cb) continue;
      this.active++;
      this.model.tool("thumbnail", { id: job.id, width: WIDTH })
        .then((r) => {
          if (r && r.ready && r.uri) { cache.set(job.key, r.uri); if (job.cb) job.cb(r.uri); }
          // Ready with no picture: the file has none, or it could not be made.
          // Asking again would only repeat the same work.
          else if (r && r.ready) this.dead.add(job.key);
          else if (job.cb) this.waiting.set(job.key + job.id, job);
        })
        .catch(() => this.dead.add(job.key))
        .finally(() => { this.active--; this.pump(); });
    }
  }
}
