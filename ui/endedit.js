// The inline end time editor under a row: an end clock time (with the
// schedule on) and a play length, Set, Reset to the natural end, and Cancel.
// Errors show in the row, never in a dialog. Loaded the first time it opens.

import { h, fmt } from "./util.js";
import { itemLength } from "./row.js";
import { lengthFromEnd, lengthFromText, toSave } from "./endtime.js";

function labelled(text, input) { return h("label.po-endf", {}, [h("span.sm.faint", { text }), input]); }

export function openEndEdit(model, row, id) {
  const it = model.item(id);
  if (!it || !row) return;
  if (row.endForm) { row.endForm.querySelector("input").focus(); return; }
  const t = row.t && row.t.start_ms != null ? row.t : null;
  const len = itemLength(it);
  const natural = it.natural_ms;
  const end = h("input.num", { type: "text", value: t ? t.end : "", placeholder: "18:00:09", "aria-label": "End time", spellcheck: "false" });
  const dur = h("input.num", { type: "text", value: len != null ? fmt(len, true) : "", placeholder: "1:30", "aria-label": "Play length", spellcheck: "false" });
  const err = h("div.po-formerr.sm", { role: "alert", hidden: true });
  let from = t ? "end" : "length";
  const result = () => (from === "end" ? lengthFromEnd(t.start_ms, end.value, t.start) : lengthFromText(dur.value));
  const close = () => { form.remove(); row.endForm = null; row.el.classList.remove("editing-end"); row.el.focus({ preventScroll: true }); };
  const show = (text) => { err.textContent = text; err.hidden = !text; };
  const apply = () => {
    const r = result();
    if (r.error) { show(r.error); (from === "end" ? end : dur).focus(); return; }
    close();
    model.update(id, { play_ms: toSave(r.play_ms, natural) });
  };
  const reset = () => { close(); model.update(id, { play_ms: 0 }); };
  // Typing in one field shows what it means in the other, so the operator sees
  // the length an end gives and the end a length gives before setting it.
  end.addEventListener("input", () => {
    from = "end";
    const r = result();
    show("");
    if (!r.error) dur.value = fmt(r.play_ms, true);
  });
  dur.addEventListener("input", () => {
    from = "length";
    const r = result();
    show("");
    if (!r.error && t) end.value = clockText(t.start_ms + r.play_ms);
  });
  const note = natural != null ? `Natural length ${fmt(natural, true)}. Shorter cuts the item, longer plays the file again.` : "";
  const form = h("div.po-endform", { role: "group", "aria-label": "End time" }, [
    t ? labelled("Ends at", end) : null,
    labelled("Plays for", dur),
    h("button.po-btn.primary", { text: "Set", onclick: apply }),
    h("button.po-btn", { text: "Reset", title: "Back to the natural end", disabled: !(it.play_ms > 0), onclick: reset }),
    h("button.po-btn", { text: "Cancel", onclick: close }),
    err,
    note ? h("div.sm.faint.po-endnote", { text: note }) : null,
  ].filter(Boolean));
  for (const ev of ["click", "dblclick", "pointerdown"]) form.addEventListener(ev, (e) => e.stopPropagation());
  form.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter" && e.target.tagName === "INPUT") { e.preventDefault(); apply(); }
    else if (e.key === "Escape") { e.preventDefault(); close(); }
  });
  row.endForm = form;
  // The row's hover buttons sit over the right of the row: hide them while editing.
  row.el.classList.add("editing-end");
  row.el.querySelector(".po-rtext").append(form);
  const first = t ? end : dur;
  first.focus();
  first.select();
}

/** A clock time as the schedule writes it, HH:MM:SS, local. */
export function clockText(ms) {
  const d = new Date(ms);
  return [d.getHours(), d.getMinutes(), d.getSeconds()].map((n) => String(n).padStart(2, "0")).join(":");
}
