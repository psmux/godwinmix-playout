// The schedule in the panel: a status button beside loop and shuffle, the
// start and end on every row, and a small form to set it.
//
// Start and end are clock times the plugin works out from the wall clock, so
// they do not move while the list plays: rows are written only when the
// schedule's version changes, never on a timer.

import { h } from "./util.js";
import { openDialog } from "./dialog.js";

const WORDS = { off: "Schedule", waiting: "Waiting", running: "On time", late: "Late", manual: "Manual", ended: "Ended" };
const DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/** What the status button says, and its colour class. */
export function chipText(sc) {
  if (!sc || !sc.active) return { text: WORDS.off, cls: "off", tip: sc && sc.problem ? sc.problem : "No schedule. Click to set a start time" };
  // A schedule that is on never reads as off, whatever the output says yet.
  const st = sc.status && sc.status !== "off" ? sc.status : "waiting";
  let text = WORDS[st] || st;
  if (st === "waiting" && sc.next_start) text = `Starts ${sc.next_start.slice(0, 5)}`;
  if (st === "late" && sc.late_ms) {
    const s = Math.round(Math.abs(sc.late_ms) / 1000);
    text = sc.late_ms < 0 ? `Early ${s}s` : `Late ${s}s`;
  }
  const ends = sc.ends ? `, ends ${sc.ends}` : "";
  const tip = st === "manual" ? "You took over. Press play to go back to the schedule" : `Schedule ${st}${ends}`;
  return { text, cls: st, tip };
}

export class ScheduleChip {
  constructor(model) {
    this.m = model;
    this.el = h("button.po-btn.tog.po-sched", { onclick: () => openScheduleEditor(model) });
    this.shown = "";
  }
  update(st) {
    const c = chipText(st && st.schedule);
    const sig = c.text + c.cls + c.tip;
    if (sig === this.shown) return;
    this.shown = sig;
    this.el.textContent = c.text;
    this.el.title = c.tip;
    this.el.className = `po-btn tog po-sched ${c.cls}`;
    this.el.classList.toggle("on", c.cls !== "off");
  }
}

/** Write each row's start and end when the schedule's times have moved. */
export function applyTimes(rows, st, last) {
  const sc = st && st.schedule;
  const version = sc && sc.active ? sc.version : null;
  if (version === last) return last;
  const byId = new Map(((sc && sc.active && sc.items) || []).map((t) => [t.id, t]));
  for (const [id, row] of rows) row.setTimes(byId.get(id) || null);
  return version;
}

function field(label, input) { return h("label.po-field", {}, [h("span.sm.faint", { text: label }), input]); }
function select(value, options) {
  return h("select", {}, options.map(([v, t]) => h("option", { value: v, text: t, selected: v === value })));
}
function today() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function openScheduleEditor(model) {
  const cur = (model.st && model.st.schedule && model.st.schedule.settings) || {};
  const { body, foot, close } = openDialog("Schedule");
  const on = h("input", { type: "checkbox", checked: cur.enabled !== false });
  const start = h("input", { type: "time", step: "1", value: cur.start || "" });
  const repeat = select(cur.repeat || "once", [["once", "Once"], ["daily", "Every day"], ["days", "On chosen days"]]);
  const date = h("input", { type: "date", value: cur.date || today() });
  const days = DAYS.map((d) => h("input", { type: "checkbox", value: d, checked: (cur.days || []).includes(d) }));
  const dayRow = h("div.po-days", {}, days.map((c, i) => h("label", {}, [c, h("span", { text: DAYS[i].slice(0, 2) })])));
  const before = select(cur.before || "black", [["black", "Black"], ["picture", "A picture"], ["last", "The last frame"]]);
  const picture = h("input", { type: "text", placeholder: "Path of the holding picture", value: cur.picture || "" });
  const atEnd = select(cur.at_end || "stop", [["stop", "Stop on black"], ["hold", "Hold the last frame"], ["loop", "Go round again"]]);
  const sync = () => {
    date.closest("label").hidden = repeat.value !== "once";
    dayRow.hidden = repeat.value !== "days";
    picture.closest("label").hidden = before.value !== "picture";
  };
  body.append(
    h("label.po-check", {}, [on, h("span", { text: "Play this list on the clock" })]),
    field("First item starts at", start), field("Repeat", repeat), field("Date", date), dayRow,
    field("Before the start show", before), field("Holding picture", picture), field("After the last item", atEnd),
    h("p.sm.faint", { text: "Each item starts when the one before ends. Times follow this computer's clock and time zone." }),
  );
  [repeat, before].forEach((s) => s.addEventListener("change", sync));
  sync();
  const save = async () => {
    if (!start.value) { start.focus(); return; }
    const sched = { enabled: on.checked, start: start.value, repeat: repeat.value, before: before.value, at_end: atEnd.value, since_ms: Date.now() };
    if (repeat.value === "once") sched.date = date.value || today();
    if (repeat.value === "days") sched.days = days.filter((c) => c.checked).map((c) => c.value);
    if (before.value === "picture") sched.picture = picture.value.trim();
    close();
    await model.write({ schedule: sched });
  };
  const clear = async () => { close(); await model.write({ schedule: null }); };
  foot.append(
    h("button.po-btn", { text: "Clear schedule", onclick: clear, disabled: !model.st || !model.st.schedule }),
    h("span.grow"),
    h("button.po-btn", { text: "Cancel", onclick: close }),
    h("button.po-btn.primary", { text: "Save", onclick: save }),
  );
  start.focus();
}
