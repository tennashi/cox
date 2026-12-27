// Holds the phone's reading of the stretches chats worked in, as
// crates/coxd/src/daemon/wire.rs tells them with the pulse: the band of
// each on the ruler, the parts it is tapped by, and the chats and the
// wakes that are of a part; and what it keeps of the ruler folded.

import assert from "node:assert/strict";
import { test } from "node:test";

import { bandOf, stretchOf, partsOf, chatsIn, wakesIn, partWokeIn, foldedIn, keepFolded, wokenBy, markName, wakeAsks } from "../page/readings/pulse.js";

const MINUTE = 60e3;
// The ruler shows six hours, now at three quarters of them.
const NOW = 1_800_000_000_000;
const FROM = NOW - 270 * MINUTE;
const TO = NOW + 90 * MINUTE;
const ago = (minutes) => NOW - minutes * MINUTE;
const worked = (chat, from, until) => ({ chat, title: `Chat ${chat}`, from, ...(until === undefined ? {} : { until }) });

test("a stretch of one chat is one thin piece from its start to its end", () => {
  const stretch = { from: ago(100), until: ago(60), steps: [{ at: ago(100), chats: 1 }], chats: [worked(4, ago(100), ago(60))] };
  assert.deepEqual(bandOf(stretch, FROM, TO, NOW), {
    from: ago(100), until: ago(60), runs: false, asks: false, pieces: [{ level: 1, share: 1 }],
  });
});

test("each step is a piece as thick as its chats, three and more alike, as wide as its share of the time", () => {
  const stretch = {
    from: ago(200),
    until: ago(100),
    steps: [
      { at: ago(200), chats: 1 },
      { at: ago(190), chats: 2 },
      { at: ago(170), chats: 3 },
      { at: ago(150), chats: 5 },
      { at: ago(130), chats: 1 },
    ],
    chats: [1, 2, 3, 4, 5].map((chat) => worked(chat, ago(200), ago(100))),
  };
  const band = bandOf(stretch, FROM, TO, NOW);
  assert.deepEqual(band.pieces.map((piece) => piece.level), [1, 2, 3, 1]);
  const shares = band.pieces.map((piece) => Number(piece.share.toFixed(6)));
  assert.deepEqual(shares, [0.1, 0.2, 0.4, 0.3]);
});

test("a stretch that started before the ruler is cut at its start, and keeps only the steps that show", () => {
  const stretch = {
    from: FROM - 60 * MINUTE,
    until: FROM + 30 * MINUTE,
    steps: [
      { at: FROM - 60 * MINUTE, chats: 3 },
      { at: FROM - 30 * MINUTE, chats: 2 },
      { at: FROM + 10 * MINUTE, chats: 1 },
    ],
    chats: [worked(1, FROM - 60 * MINUTE, FROM + 30 * MINUTE)],
  };
  const band = bandOf(stretch, FROM, TO, NOW);
  assert.equal(band.from, FROM);
  assert.equal(band.until, FROM + 30 * MINUTE);
  assert.deepEqual(band.pieces.map((piece) => [piece.level, Number(piece.share.toFixed(6))]), [[2, 0.333333], [1, 0.666667]]);
});

test("a stretch that runs still ends at now, and says whether a chat of it asks", () => {
  const stretch = { from: ago(20), steps: [{ at: ago(20), chats: 1 }, { at: ago(5), chats: 2 }], chats: [worked(1, ago(20)), worked(2, ago(5))] };
  const band = bandOf(stretch, FROM, TO, NOW);
  assert.equal(band.until, NOW);
  assert.equal(band.runs, true);
  assert.equal(band.asks, false);
  assert.deepEqual(band.pieces, [{ level: 1, share: 0.75 }, { level: 2, share: 0.25 }]);

  const asking = { ...stretch, chats: [worked(1, ago(20)), { ...worked(2, ago(5)), asks: true }] };
  assert.equal(bandOf(asking, FROM, TO, NOW).asks, true);
});

test("a stretch that started this moment is a band of no time, whole its step", () => {
  const stretch = { from: NOW, steps: [{ at: NOW, chats: 2 }], chats: [worked(1, NOW), worked(2, NOW)] };
  assert.deepEqual(bandOf(stretch, FROM, TO, NOW).pieces, [{ level: 2, share: 1 }]);
});

test("a ruler moved back cuts a stretch that runs still at its end, which is not the stretch's", () => {
  const stretch = { from: ago(400), steps: [{ at: ago(400), chats: 1 }], chats: [worked(1, ago(400))] };
  const band = bandOf(stretch, FROM - 180 * MINUTE, TO - 180 * MINUTE, NOW);
  assert.equal(band.until, TO - 180 * MINUTE);
  assert.equal(band.runs, false);
});

test("a stretch none of which shows is no band", () => {
  const before = { from: FROM - 90 * MINUTE, until: FROM - 60 * MINUTE, steps: [{ at: FROM - 90 * MINUTE, chats: 1 }], chats: [] };
  assert.equal(bandOf(before, FROM, TO, NOW), null);
  const after = { from: ago(30), until: ago(10), steps: [{ at: ago(30), chats: 1 }], chats: [] };
  assert.equal(bandOf(after, FROM - 360 * MINUTE, TO - 360 * MINUTE, NOW), null);
});

test("a wake is of the stretch it woke in, or that ended within two minutes before it", () => {
  const stretch = { from: ago(100), until: ago(60), steps: [{ at: ago(100), chats: 1 }], chats: [] };
  assert.equal(stretchOf([stretch], ago(101), NOW), null);
  assert.equal(stretchOf([stretch], ago(80), NOW), stretch);
  assert.equal(stretchOf([stretch], ago(58), NOW), stretch);
  assert.equal(stretchOf([stretch], ago(57), NOW), null);
});

test("a wake while a stretch runs still is of it", () => {
  const stretch = { from: ago(20), steps: [{ at: ago(20), chats: 1 }], chats: [] };
  assert.equal(stretchOf([stretch], ago(30), NOW), null);
  assert.equal(stretchOf([stretch], ago(1), NOW), stretch);
});

test("a wake just after one stretch ended and while the next lasts is of the one it woke in", () => {
  const ended = { from: ago(100), until: ago(60), steps: [{ at: ago(100), chats: 1 }], chats: [] };
  const next = { from: ago(59), until: ago(40), steps: [{ at: ago(59), chats: 1 }], chats: [] };
  assert.equal(stretchOf([ended, next], ago(58.5), NOW), next);
  assert.equal(stretchOf([ended, next], ago(59.5), NOW), ended);
});

const HOUR = 60 * MINUTE;
const QUARTER = 15 * MINUTE;
// A whole hour since the epoch, and a stretch of three hours from twenty
// minutes after it, all of which a ruler shows.
const TOP = Math.floor(ago(600) / HOUR) * HOUR;
const past = (minutes) => TOP + minutes * MINUTE;
const three = {
  from: past(20),
  until: past(200),
  steps: [{ at: past(20), chats: 2 }, { at: past(50), chats: 1 }, { at: past(130), chats: 2 }],
  chats: [
    worked(7, past(20), past(50)),
    worked(8, past(20), past(130)),
    worked(9, past(130), past(200)),
    worked(7, past(150), past(200)),
  ],
};
const shown = (stretch) => bandOf(stretch, TOP - HOUR, NOW + HOUR, NOW);
const spans = (parts) => parts.map((part) => [(part.from - TOP) / MINUTE, (part.until - TOP) / MINUTE]);

test("where a day shows, a band of three hours is tapped by the hours, the first and the last shorter", () => {
  const parts = partsOf(shown(three), HOUR);
  assert.deepEqual(spans(parts), [[20, 60], [60, 120], [120, 180], [180, 200]]);
  assert.deepEqual(parts.map((part) => (part.at - TOP) / MINUTE), [0, 60, 120, 180]);
  assert.deepEqual(parts.map((part) => [part.starts, part.ends, part.runs]), [[true, false, false], [false, false, false], [false, false, false], [false, true, false]]);
});

test("where six hours show, the same band is tapped by the quarters", () => {
  const parts = partsOf(shown(three), QUARTER);
  assert.equal(parts.length, 13);
  assert.deepEqual(spans(parts).slice(0, 2), [[20, 30], [30, 45]]);
  assert.deepEqual(spans(parts).slice(-2), [[180, 195], [195, 200]]);
  assert.equal(parts.filter((part) => part.ends).length, 1);
});

test("a band inside one hour is one part, which starts and ends it", () => {
  const short = { from: past(20), until: past(21.5), steps: [{ at: past(20), chats: 1 }], chats: [worked(7, past(20), past(21.5))] };
  const parts = partsOf(shown(short), HOUR);
  assert.deepEqual(spans(parts), [[20, 21.5]]);
  assert.deepEqual([parts[0].starts, parts[0].ends], [true, true]);
  assert.deepEqual(partsOf(shown(short), QUARTER).length, 1);
});

test("a band that ends at an hour has no part of no time after it", () => {
  const even = { from: past(30), until: past(120), steps: [{ at: past(30), chats: 1 }], chats: [] };
  assert.deepEqual(spans(partsOf(shown(even), HOUR)), [[30, 60], [60, 120]]);
});

test("a part the ruler cuts the start off is named by the cut it starts in, wherever the ruler starts", () => {
  const one = partsOf(bandOf(three, past(33), NOW + HOUR, NOW), HOUR)[0];
  const other = partsOf(bandOf(three, past(47), NOW + HOUR, NOW), HOUR)[0];
  assert.equal(one.from, past(33));
  assert.equal(other.from, past(47));
  assert.equal(one.at, TOP);
  assert.equal(other.at, TOP);
});

test("the open end of a band that runs still is the part that runs", () => {
  const start = Math.floor(ago(130) / HOUR) * HOUR + 10 * MINUTE;
  const stretch = { from: start, steps: [{ at: start, chats: 1 }], chats: [worked(7, start)] };
  const parts = partsOf(bandOf(stretch, FROM, TO, NOW), HOUR);
  assert.deepEqual(parts.map((part) => part.runs), parts.map((part, at) => at === parts.length - 1));
  assert.equal(parts[parts.length - 1].until, NOW);
});

test("a part's chats are those that worked in it, one that worked twice in it once", () => {
  const [first, second, third, last] = partsOf(shown(three), HOUR);
  const rows = (part) => chatsIn(three, part, NOW).map((row) => [row.chat, (row.from - TOP) / MINUTE, (row.until - TOP) / MINUTE]);
  assert.deepEqual(rows(first), [[7, 20, 50], [8, 20, 130]]);
  assert.deepEqual(rows(second), [[8, 20, 130]]);
  assert.deepEqual(rows(third), [[8, 20, 130], [9, 130, 200], [7, 150, 200]]);
  assert.deepEqual(rows(last), [[9, 130, 200], [7, 150, 200]]);
  const whole = { from: three.from, until: three.until };
  assert.deepEqual(rows(whole), [[7, 20, 200], [8, 20, 130], [9, 130, 200]]);
});

test("a chat that stopped at a cut is not of the part after it, nor one that starts at a cut of the part before", () => {
  const stretch = { from: past(30), until: past(90), steps: [{ at: past(30), chats: 1 }], chats: [worked(7, past(30), past(60)), worked(8, past(60), past(90))] };
  const [first, second] = partsOf(shown(stretch), HOUR);
  assert.deepEqual(chatsIn(stretch, first, NOW).map((row) => row.chat), [7]);
  assert.deepEqual(chatsIn(stretch, second, NOW).map((row) => row.chat), [8]);
});

test("a chat that worked, stopped and works again runs still, and asks where it does", () => {
  const stretch = {
    from: ago(50),
    steps: [{ at: ago(50), chats: 2 }],
    chats: [worked(7, ago(50), ago(40)), worked(8, ago(50)), { ...worked(7, ago(10)), asks: true }],
  };
  const part = { from: ago(50), until: NOW };
  assert.deepEqual(chatsIn(stretch, part, NOW), [
    { chat: 7, title: "Chat 7", from: ago(50), asks: true },
    { chat: 8, title: "Chat 8", from: ago(50) },
  ]);
  assert.deepEqual(chatsIn(stretch, { from: ago(45), until: ago(20) }, NOW), [
    { chat: 7, title: "Chat 7", from: ago(50), until: ago(40) },
    { chat: 8, title: "Chat 8", from: ago(50) },
  ]);
});

test("a wake is of the part it woke in, one at a cut of the part that starts there", () => {
  const parts = partsOf(shown(three), HOUR);
  const wakes = [{ at: past(19), entry: 1 }, { at: past(59), entry: 2 }, { at: past(60), entry: 3 }, { at: past(119), entry: 4 }, { at: past(190), entry: 5 }];
  assert.deepEqual(parts.map((part) => wakesIn(part, wakes).map((wake) => wake.entry)), [[2], [3, 4], [], [5]]);
  assert.equal(partWokeIn(parts, past(60)), parts[1]);
  assert.equal(partWokeIn(parts, past(19)), null);
});

test("a wake within two minutes after a stretch ended is of its last part, and one later of none", () => {
  const parts = partsOf(shown(three), HOUR);
  const wakes = [{ at: past(202), entry: 1 }, { at: past(203), entry: 2 }];
  assert.deepEqual(parts.map((part) => wakesIn(part, wakes).map((wake) => wake.entry)), [[], [], [], [1]]);
  assert.equal(partWokeIn(parts, past(202)), parts[3]);
  assert.equal(partWokeIn(parts, past(203)), null);
});

// What a page keeps across its loads, as `localStorage` holds it.
function storageOf() {
  const kept = new Map();
  return {
    getItem: (key) => (kept.has(key) ? kept.get(key) : null),
    setItem: (key, value) => kept.set(key, String(value)),
    removeItem: (key) => kept.delete(key),
  };
}

test("the ruler is open until the human folds it, and stays as they left it across the page's loads", () => {
  const storage = storageOf();
  assert.equal(foldedIn(() => storage), false);
  keepFolded(() => storage, true);
  assert.equal(foldedIn(() => storage), true);
  keepFolded(() => storage, false);
  assert.equal(foldedIn(() => storage), false);
});

test("a page that may keep nothing shows the ruler open, and folds it for this load", () => {
  const refuses = () => {
    throw new Error("The operation is insecure.");
  };
  assert.equal(foldedIn(refuses), false);
  assert.doesNotThrow(() => keepFolded(refuses, true));
});

test("a wake goes by what woke it: its lane, what its rows say first, and its name", () => {
  assert.deepEqual(wokenBy({ schedule: { name: "watch" } }), { lane: "Schedule", source: "Schedule", name: "watch", named: [] });
  assert.deepEqual(wokenBy({ booked: { why: "Look at CI." } }), { lane: "Booked", source: "Booked", name: "Look at CI.", named: [] });
  assert.deepEqual(wokenBy({ chats: { chats: 1, ended: 1, named: ["Cart (shop)"] } }), { lane: "Chats", source: "Chats", name: "1 chat", named: ["Cart (shop)"] });
  // One kept before wakes named their chats.
  assert.deepEqual(wokenBy({ chats: { chats: 2, ended: 0 } }).named, []);
});

test("a wake on a start of Cox is on the lane of the chats, and says it is one", () => {
  const start = { start: { chats: 2, named: ["Cart (shop)", "Notes"] } };
  assert.deepEqual(wokenBy(start), { lane: "Chats", source: "Start", name: "2 chats", named: ["Cart (shop)", "Notes"] });
  assert.equal(markName(start), "Start · 2 chats");
  assert.equal(markName({ chats: { chats: 2, ended: 1 } }), "2 chats");
  assert.deepEqual(wokenBy({ start: {} }), { lane: "Chats", source: "Start", name: "0 chats", named: [] });
});

test("a wake asks when it tells of more chats than ended a turn, and found something", () => {
  assert.equal(wakeAsks({ chats: { chats: 2, ended: 1 } }, "found"), true);
  assert.equal(wakeAsks({ chats: { chats: 2, ended: 2 } }, "found"), false);
  assert.equal(wakeAsks({ chats: { chats: 2, ended: 1 } }, "quiet"), false);
  assert.equal(wakeAsks({ start: { chats: 2 } }, "found"), false);
  assert.equal(wakeAsks({ schedule: { name: "watch" } }, "works"), false);
});
