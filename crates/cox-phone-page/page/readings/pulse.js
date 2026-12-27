// How the ruler of the standing thread reads the stretches chats worked
// in, as coxd tells them with the pulse (`busy` of /pulse, `Busy` of
// crates/coxd/src/daemon/wire.rs): the band a stretch is on the lane of
// the chats, the parts the band is tapped by, and which chats and which
// wakes on the chats are of a part; and whether the human folded the
// ruler. It touches no page, so that Node.js runs it as the phone does.

// How long after a stretch ended a wake on the chats is still of it: the
// thread wakes on a chat's report a moment after the chat stopped.
const WAKE_AFTER = 120e3;

// How many `chats` a wake tells of, in words.
function chatsCounted(chats) {
  return `${chats} ${chats === 1 ? "chat" : "chats"}`;
}

// What a wake on `by` goes by, as `WokenBy` of
// crates/cox-core/src/entry.rs tells it: its `lane` on the ruler, what
// its rows say first, its `source`, then its `name`, and the chats it
// tells of, as it names them. A start has no lane of its own: it tells
// of the chats.
function wokenBy(by) {
  if (by && by.booked) return { lane: "Booked", source: "Booked", name: by.booked.why, named: [] };
  if (by && by.chats) return { lane: "Chats", source: "Chats", name: chatsCounted(by.chats.chats), named: by.chats.named || [] };
  if (by && by.start) return { lane: "Chats", source: "Start", name: chatsCounted(by.start.chats || 0), named: by.start.named || [] };
  return { lane: "Schedule", source: "Schedule", name: by && by.schedule ? by.schedule.name : "", named: [] };
}

// What the mark of a wake on `by` says on the ruler, where its lane says
// what woke it: its name, and of a start, that it is one.
function markName(by) {
  const { lane, source, name } = wokenBy(by);
  return lane === source ? name : `${source} · ${name}`;
}

// Whether a wake on `by` that came to `came` tells of a chat that asks
// the human: one on more chats than ended a turn, unless it found
// nothing.
function wakeAsks(by, came) {
  return Boolean(by && by.chats) && came !== "quiet" && by.chats.chats > by.chats.ended;
}

// How thick the band is where `chats` work at once: 1, 2, or 3 for three
// and more.
function levelOf(chats) {
  return Math.min(Math.max(chats, 1), 3);
}

// The band `stretch` is on a ruler that shows `from` to `to` at `now`:
// the part of it that shows, from `from` to `until`, cut at the ruler's
// ends and at now, which is where one that runs still ends; whether it
// `runs` still, and whether a chat of it `asks`; and its `pieces`, the
// first first, each with its `level` and its `share` of the time drawn,
// those of one level that follow each other as one. Null when none of it
// shows.
function bandOf(stretch, from, to, now) {
  const runs = stretch.until === undefined || stretch.until === null;
  const ends = Math.min(runs ? now : stretch.until, now);
  const start = Math.max(stretch.from, from);
  const until = Math.min(ends, to);
  if (until < start) return null;
  const drawn = until - start;
  const pieces = [];
  const steps = stretch.steps || [];
  steps.forEach((step, at) => {
    const next = at + 1 < steps.length ? steps[at + 1].at : ends;
    const lasts = Math.min(next, until) - Math.max(step.at, start);
    // A band of no time, as of a chat that started this moment, is whole
    // the step it stands in.
    const holds = drawn > 0 ? lasts > 0 : step.at <= start && next >= start;
    if (!holds) return;
    const level = levelOf(step.chats);
    const share = drawn > 0 ? lasts / drawn : 1;
    const last = pieces[pieces.length - 1];
    if (last && last.level === level) last.share += share;
    else pieces.push({ level, share });
  });
  if (!pieces.length) pieces.push({ level: levelOf((stretch.chats || []).length), share: 1 });
  return {
    from: start,
    until,
    // One cut at the ruler's end runs on, but its open end does not show.
    runs: runs && until === ends,
    asks: (stretch.chats || []).some((chat) => chat.asks),
    pieces,
  };
}

// Whether a wake at `at` is of `stretch` at `now`: it woke while the
// stretch lasted, or within two minutes of its end.
function wokeIn(stretch, at, now) {
  const runs = stretch.until === undefined || stretch.until === null;
  return at >= stretch.from && at <= (runs ? now : stretch.until) + WAKE_AFTER;
}

// The stretch among `busy` that a wake at `at` is of at `now`: the one
// it woke in, or else the one that ended within two minutes before it.
// Null when it is of none.
function stretchOf(busy, at, now) {
  const of = busy.filter((stretch) => wokeIn(stretch, at, now));
  const lasted = (stretch) => stretch.until === undefined || stretch.until === null || at <= stretch.until;
  return of.find(lasted) || of[of.length - 1] || null;
}

// The parts a `band` is tapped by, the first first: what of it is drawn,
// cut at each whole `every` milliseconds since the epoch, as at the
// hours. Each is from `from` to `until`, and `at` is the cut it starts
// in, which names it whatever the ruler cuts off its start. The first
// `starts` the band, the last `ends` it, and `runs` where the band does. A band that crosses
// no cut is one part.
function partsOf(band, every) {
  const parts = [];
  let from = band.from;
  do {
    const at = Math.floor(from / every) * every;
    const until = Math.min(at + every, band.until);
    const ends = until === band.until;
    parts.push({ at, from, until, starts: !parts.length, ends, runs: ends && band.runs });
    from = until;
  } while (from < band.until);
  return parts;
}

// The chats of `stretch` that worked in `part` at `now`, by when each
// first did: one that worked there more than once is one row, from the
// first time to the last, which `asks` or lacks its `until` where the
// chat does so still.
function chatsIn(stretch, part, now) {
  // A part of no time, as of a chat that started this moment, holds what
  // works at that moment.
  const none = part.until === part.from;
  const rows = new Map();
  for (const worked of stretch.chats || []) {
    const runs = worked.until === undefined || worked.until === null;
    const until = runs ? now : worked.until;
    const within = none ? worked.from <= part.from && until >= part.from : worked.from < part.until && until > part.from;
    if (!within) continue;
    const row = rows.get(worked.chat);
    if (!row) {
      rows.set(worked.chat, { ...worked });
      continue;
    }
    if (runs) delete row.until;
    else if (row.until !== undefined && row.until !== null) row.until = Math.max(row.until, worked.until);
    if (worked.asks) row.asks = true;
  }
  return [...rows.values()];
}

// Whether a wake at `at` is of `part`: it woke in it, a wake at a cut in
// the part that starts there, or, of the part that ends its band, within
// two minutes after it.
function wokeInPart(part, at) {
  return at >= part.from && (part.ends ? at <= part.until + WAKE_AFTER : at < part.until);
}

// Those of `wakes`, each with when it woke as `at`, that are of `part`,
// in their order.
function wakesIn(part, wakes) {
  return wakes.filter((wake) => wokeInPart(part, wake.at));
}

// The part among `parts` that a wake at `at` is of, or null.
function partWokeIn(parts, at) {
  return parts.find((part) => wokeInPart(part, at)) || null;
}

// Whether the human folded the ruler to its top line, as the page keeps
// it across its loads under `FOLDED` in what `storage` answers, which is
// the page's own: open unless kept, and where the page may keep nothing.
const FOLDED = "pulse.folded";
function foldedIn(storage) {
  try {
    return storage().getItem(FOLDED) === "1";
  } catch (_) {
    return false;
  }
}

// Keeps whether the ruler is `folded` in what `storage` answers.
function keepFolded(storage, folded) {
  try {
    if (folded) storage().setItem(FOLDED, "1");
    else storage().removeItem(FOLDED);
  } catch (_) {
    // It holds for this load of the page all the same.
  }
}

export { bandOf, stretchOf, partsOf, chatsIn, wakesIn, partWokeIn, foldedIn, keepFolded, wokenBy, markName, wakeAsks };
