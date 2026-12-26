// The ruler of the standing thread's day: when it woke, what woke it,
// and which chats worked when.

import { el, head, main } from "../kit/dom.js";
import { drawNow, redraw } from "../kit/redraw.js";
import { chat, thread } from "../kit/state.js";
import { bandOf, chatsIn, foldedIn, keepFolded, partWokeIn, partsOf, stretchOf, wakesIn } from "../readings/pulse.js";
import { clock } from "../readings/words.js";
import { readEarlier } from "../viewers/details.js";
import { openWakes } from "../viewers/wakes.js";

// The standing thread's ruler, under the top's bar while its side
// shows: its wakes on an axis of time, as the window's float draws them.
// What woke the thread is the lane a mark is on, and what the wake came
// to is the mark: a tick for one that found nothing, a dot for one that
// found something, a ring for one that is due. `span` hours show, now at
// three quarters, moved by `pan` half spans. coxd tells the wakes of the
// span shown, `told`, as the page asks, `asked`, read by when they woke,
// however long the conversation is; the wakes booked are the thread's
// row's. `sel` is the mark the human tapped, by its key, said in a strip
// under the lanes; `jump` the entry the conversation goes to once it is
// drawn. On the lane of the chats a band shows each stretch chats worked
// in, as thick as the chats at work at once, and a wake is a thin edge
// over it, which a dot would hide. A band is tapped by parts, since
// chats seldom all stop and a stretch lasts for hours: what of it shows,
// cut at the hours of a day's span and at the quarters of a shorter one.
// A part is chosen as a mark is, by the key of its stretch and the cut
// it starts in, and its strip tells the chats that worked in it.
// `folded` is whether the human folded the ruler to its top line, which
// leaves the conversation its room: the page keeps it across its loads.
const pulse = { span: 24, pan: 0, told: null, asked: null, sel: null, jump: null, folded: foldedIn(() => localStorage) };
const HOUR = 3600e3;
const LANES = ["Schedule", "Booked", "Chats"];
const CAME = { found: "Found", quiet: "Nothing found", due: "Due", works: "At work" };
// The runs of quiet wakes the human opened from the ruler, each by the
// place of a wake of it: the conversation shows no other.
const shownQuiet = new Set();

// The span of time the ruler shows now, in milliseconds since the epoch.
function pulseShows(now) {
  const span = pulse.span * HOUR;
  const from = now - span * 0.75 + pulse.pan * span / 2;
  return [from, from + span];
}

// Asks coxd the wakes of the span the ruler shows, out to whole minutes,
// while the thread's side shows.
function askPulse() {
  if (!chat || !chat.thread || !thread()) return;
  const [from, to] = pulseShows(Date.now());
  const asked = { from: Math.floor(from / 60000) * 60000, to: Math.ceil(to / 60000) * 60000 };
  pulse.asked = asked;
  fetch(`/pulse?from=${asked.from}&to=${asked.to}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      if (!told || pulse.asked !== asked) return;
      pulse.told = told;
      redraw();
    });
}
// Now moves along the ruler.
setInterval(() => { if (chat && chat.thread) { askPulse(); redraw(); } }, 60000);

// What a wake on `by` goes by on the ruler: its lane, and its name.
function wokenBy(by) {
  if (by && by.booked) return ["Booked", by.booked.why];
  if (by && by.chats) return ["Chats", `${by.chats.chats} ${by.chats.chats === 1 ? "chat" : "chats"}`];
  return ["Schedule", by && by.schedule ? by.schedule.name : ""];
}

// The wakes in the span the ruler shows at `now`, the first first: those
// that went, as coxd told them, the times its schedules wake it next,
// and those of the thread's `row` that it booked.
function pulseMarks(row, now) {
  const [from, to] = pulseShows(now);
  const within = (at) => at >= from && at <= to;
  const marks = [];
  const told = pulse.told || {};
  for (const woke of told.woke || []) {
    if (!within(woke.at)) continue;
    const [lane, name] = wokenBy(woke.by);
    const came = woke.came || "works";
    // A wake on more chats than ended tells of one that asks the human.
    const asks = lane === "Chats" && came !== "quiet" && woke.by.chats.chats > woke.by.chats.ended;
    marks.push({ key: `e${woke.entry}`, at: woke.at, lane, came, asks, name, line: woke.line || null, entry: woke.entry });
  }
  for (const due of told.due || []) {
    if (due.at > now && within(due.at)) marks.push({ key: `s${due.at}`, at: due.at, lane: "Schedule", came: "due", name: due.name, line: null });
  }
  for (const wake of (row && row.wakes) || []) {
    if (within(wake.at)) marks.push({ key: `b${wake.id}`, at: wake.at, lane: "Booked", came: "due", name: wake.why, line: null, booked: wake.id });
  }
  return marks.sort((a, b) => a.at - b.at);
}

// Goes where `mark` goes in the conversation: the turn of a wake that
// found something; the run of quiet wakes one that found nothing is of,
// opened there.
async function pulseGo(mark) {
  // Of a long conversation, the page holds the last entries: it reads
  // back to the wake's.
  const reading = chat;
  while (chat === reading && reading.from > mark.entry) {
    if (!(await readEarlier())) break;
  }
  if (chat !== reading) return;
  if (mark.came === "quiet") shownQuiet.add(mark.entry);
  pulse.jump = { entry: mark.entry };
  drawNow();
}

// A chat that worked in a part of a band, as a row of the strip that
// opens it: its project, its title, and from when until when it worked,
// or that it runs or asks still.
function workedRow(worked) {
  const until = worked.asks ? "asking" : worked.until == null ? "running" : clock(worked.until);
  return el("a", { class: "worked-chat", href: `#kept/${worked.chat}` },
    worked.project ? el("span", { class: "source" }, worked.project) : null,
    el("span", { class: "name" }, worked.title),
    el("span", { class: worked.asks ? "lasted asks" : "lasted" }, `${clock(worked.from)}–${until}`));
}

// From when until when a part of a band lasts, in words: its open end
// runs still.
function partWords(part) {
  return `${clock(part.from)}–${part.runs ? "running" : clock(part.until)}`;
}

// How many `chats` there are, in words.
function chatsWords(chats) {
  return `${chats.length} ${chats.length === 1 ? "chat" : "chats"}`;
}

// What the mark or the part of a band tapped says, in a strip under the
// lanes, of its `wakes` and of the `part` chats worked in, if one is of
// it, with the `chats` that did. Where a wake `leads`, the strip is the
// wake's: when, what woke the thread, by name, what it came to, one line
// of it, `Show`, which goes to it in the conversation, then the chats of
// its part. Where the part leads, the strip is the part's: from when
// until when it lasts, each chat, which opens it, then each wake of the
// part in a row. `Hide` puts the strip away.
function pulseDetail({ wakes, part, chats, leads }) {
  const hide = el("button", { type: "button", class: "pulse-chip", onclick: () => { pulse.sel = null; drawNow(); } }, "Hide");
  const show = (mark) => (mark.entry !== undefined
    ? el("button", { type: "button", class: "pulse-chip", onclick: () => pulseGo(mark) }, "Show") : null);
  const came = (mark) => el("span", { class: `came ${mark.asks ? "asks" : mark.came}` }, mark.asks ? "A chat asks" : CAME[mark.came]);
  const worked = part ? el("div", { class: "worked" }, chats.map(workedRow)) : null;
  if (leads === "wake") {
    const mark = wakes[0];
    return el("div", { class: "pulse-detail" },
      el("div", { class: "says" },
        el("span", { class: "when" }, clock(mark.at)),
        el("span", { class: "source" }, mark.lane),
        el("span", { class: "name" }, mark.name),
        came(mark)),
      el("div", { class: "does" }, el("span", { class: "line" }, mark.line || ""), show(mark), hide),
      worked);
  }
  return el("div", { class: "pulse-detail" },
    el("div", { class: "says" },
      el("span", { class: "when" }, partWords(part)),
      el("span", { class: "source" }, "Chats"),
      el("span", { class: "name" }, chatsWords(chats)),
      hide),
    worked,
    wakes.map((mark) => el("div", { class: "does woke" },
      el("span", { class: "when" }, clock(mark.at)),
      came(mark),
      el("span", { class: "line" }, mark.line || ""),
      show(mark))));
}

// `node`, with `value` as the `side` of its style it is placed by: the
// page's policy lets a style be set so, and not written as an attribute.
function put(node, side, value) {
  node.style[side] = value;
  return node;
}

// Draws the ruler under the top's bar, of the thread as its `row` lists
// it, or hides it where another side or a chat shows. Folded, it is its
// counts alone.
function drawPulse(row) {
  head.pulse.hidden = !row;
  if (!row) return;
  if (!pulse.asked) askPulse();
  const now = Date.now();
  const [from, to] = pulseShows(now);
  const span = to - from;
  const along = (at) => `${(((at - from) / span) * 100).toFixed(3)}%`;
  const marks = pulseMarks(row, now);
  const busy = (pulse.told && pulse.told.busy) || [];
  const bands = busy.map((stretch) => ({ stretch, band: bandOf(stretch, from, to, now) }))
    .filter((one) => one.band)
    .map((one) => ({ ...one, parts: partsOf(one.band, pulse.span === 6 ? HOUR / 4 : HOUR) }));
  const parts = bands.flatMap(({ stretch, parts }) => parts.map((part) => ({
    key: `c${stretch.from}:${part.at}`, part, chats: chatsIn(stretch, part, now),
  })));
  const went = marks.filter((mark) => mark.came !== "due");
  const found = went.filter((mark) => mark.came === "found").length;
  const later = ((row && row.wakes) || []).filter((wake) => wake.at > to).length;
  const two = (number) => String(number).padStart(2, "0");
  const step = (by, name, path) => el("button", {
    type: "button", class: "step", "aria-label": name, title: name,
    onclick: () => { pulse.pan += by; pulse.sel = null; askPulse(); drawNow(); },
  }, el("span", { class: "chevron", "data-way": path }));
  // The counts fold the ruler to this line, and open it again. Folded,
  // nothing says which span they count, so they count the one about now.
  const fold = el("button", {
    type: "button", class: "fold", "aria-expanded": String(!pulse.folded),
    "aria-label": pulse.folded ? "Show the ruler" : "Fold the ruler",
    onclick: () => {
      pulse.folded = !pulse.folded;
      pulse.sel = null;
      keepFolded(() => localStorage, pulse.folded);
      if (pulse.folded && pulse.pan) {
        pulse.pan = 0;
        askPulse();
      }
      drawNow();
    },
  },
  el("span", { class: "chevron", "data-way": pulse.folded ? "later" : "down" }),
  el("span", { class: "counts" },
    el("b", {}, String(went.length)), ` ${went.length === 1 ? "wake" : "wakes"} · `, el("b", {}, String(found)), " found"));
  if (pulse.folded) {
    head.pulse.replaceChildren(el("div", { class: "pulse-top" }, fold));
    return;
  }
  const top = el("div", { class: "pulse-top" },
    fold,
    el("span", { class: "grow" }),
    pulse.pan ? el("button", {
      type: "button", class: "now", onclick: () => { pulse.pan = 0; pulse.sel = null; askPulse(); drawNow(); },
    }, "Now") : null,
    step(-1, "Earlier", "earlier"),
    step(1, "Later", "later"),
    el("span", { class: "spans", role: "tablist", "aria-label": "The span of time shown" }, [6, 24].map((hours) => el("button", {
      type: "button", role: "tab", "aria-selected": String(pulse.span === hours),
      onclick: () => { pulse.span = hours; pulse.pan = 0; pulse.sel = null; askPulse(); drawNow(); },
    }, `${hours}h`))));
  // The whole hours: each third of a day's span, each of a shorter one.
  const every = pulse.span === 6 ? 1 : 3;
  const hours = [];
  const first = new Date(from);
  first.setMinutes(0, 0, 0);
  for (let at = first.getTime(); at <= to; at += HOUR) {
    const hour = new Date(at);
    if (at < from || hour.getHours() % every) continue;
    const day = hour.getHours() === 0;
    const near = Math.abs(at - now) < span * 0.12;
    hours.push(put(el("i", { class: day ? "grid day" : "grid" }), "left", along(at)));
    if (!near) {
      hours.push(put(el("span", { class: day ? "hour day" : "hour" },
        day ? `${two(hour.getMonth() + 1)}/${two(hour.getDate())}` : String(hour.getHours())), "left", along(at)));
    }
  }
  // A band and its parts are placed by their ends, so that one too
  // short to show, which is drawn wider, grows back from where the chats
  // stopped, and one that runs still ends at now. A band's pieces share
  // its width by the time each lasted.
  const placed = (node, starts, ends) => {
    put(node, "right", `${(((to - ends) / span) * 100).toFixed(3)}%`);
    return put(node, "width", `${(((ends - starts) / span) * 100).toFixed(3)}%`);
  };
  const bandOn = ({ band }) => placed(el("div", { class: "band" },
    band.pieces.map((piece) => put(el("i", { class: `level${piece.level}` }), "flexGrow", String(piece.share))),
    band.runs && band.asks ? el("b", {}) : null), band.from, band.until);
  const partOn = ({ key, part, chats }) => placed(el("button", {
    type: "button",
    class: `part${part.starts ? " starts" : ""}${part.ends ? " ends" : ""}${pulse.sel === key ? " sel" : ""}`,
    "aria-label": `${partWords(part)} Chats ${chatsWords(chats)}${chats.some((chat) => chat.asks) ? " A chat asks" : ""}`,
    onclick: () => { pulse.sel = key; drawNow(); },
  }), part.from, part.until);
  const lane = (name) => el("div", { class: "lane" },
    name === "Chats" ? [bands.map(bandOn), parts.map(partOn)] : null,
    marks.filter((mark) => mark.lane === name).map((mark) => put(el("button", {
      type: "button",
      class: `mark ${mark.came}${mark.lane === "Booked" ? " booked" : ""}${mark.lane === "Chats" ? " edge" : ""}${mark.asks ? " asks" : ""}${pulse.sel === mark.key ? " sel" : ""}`,
      "aria-label": `${clock(mark.at)} ${mark.lane} ${mark.asks ? "A chat asks" : CAME[mark.came]}`,
      onclick: () => {
        pulse.sel = mark.key;
        // A wake booked opens the wakes booked at once, its row lit: what
        // a tap on it is for.
        if (mark.booked !== undefined) openWakes(mark.booked);
        else drawNow();
      },
    }, el("i", {})), "left", along(mark.at))),
    name === "Booked" && later ? el("span", { class: "beyond" }, `${later} later`) : null);
  const nowShows = now >= from && now <= to;
  const field = el("div", { class: "field" },
    put(el("div", { class: "past" }), "width", nowShows ? along(now) : now > to ? "100%" : "0"),
    hours,
    LANES.map(lane),
    nowShows ? put(el("i", { class: "now-line" }), "left", along(now)) : null,
    nowShows ? put(el("span", { class: "now-label" }, `Now ${two(new Date(now).getHours())}:${two(new Date(now).getMinutes())}`), "left", along(now)) : null);
  const onChats = (mark) => mark.lane === "Chats" && mark.entry !== undefined;
  const mark = marks.find((one) => one.key === pulse.sel);
  const tapped = parts.find((one) => one.key === pulse.sel);
  const partOfWake = (wake) => {
    const stretch = onChats(wake) ? stretchOf(busy, wake.at, now) : null;
    const band = stretch && bands.find((one) => one.stretch === stretch);
    const part = band ? partWokeIn(band.parts, wake.at) : null;
    return part ? { part, chats: chatsIn(stretch, part, now) } : {};
  };
  const chosen = mark
    ? { wakes: [mark], ...partOfWake(mark), leads: "wake" }
    : tapped ? { wakes: wakesIn(tapped.part, marks.filter(onChats)), part: tapped.part, chats: tapped.chats, leads: "part" } : null;
  // The chats of a part scroll in the strip: a strip drawn again
  // stays where the human scrolled it to.
  const was = head.pulse.querySelector(".worked");
  const scrolled = was ? was.scrollTop : 0;
  head.pulse.replaceChildren(top,
    el("div", { class: "lanes" },
      el("div", { class: "names" }, LANES.map((name) => el("span", {}, name))),
      field),
    ...(chosen ? [pulseDetail(chosen)] : []));
  const worked = head.pulse.querySelector(".worked");
  if (worked) worked.scrollTop = scrolled;
}

// Once the conversation is drawn, goes where the ruler was asked to: to
// the row of a wake, or of a run of quiet wakes, by the place of its
// entry, which it marks a moment.
function pulseJump() {
  const jump = pulse.jump;
  if (!jump) return;
  pulse.jump = null;
  const to = main.querySelector(`[data-wake="${jump.entry}"]`) || main.querySelector(`[data-run~="${jump.entry}"]`);
  if (!to) return;
  const under = document.getElementById("head").offsetHeight;
  window.scrollTo(0, window.scrollY + to.getBoundingClientRect().top - under - 10);
  to.classList.add("flash");
  setTimeout(() => to.classList.remove("flash"), 1600);
}

export { askPulse, drawPulse, pulse, pulseJump, shownQuiet, wokenBy };
