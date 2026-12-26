// The foot of a conversation: the line the human writes, what they hand
// with it, the commands the agent takes, and the buttons beside them.

import { compose, el, settle } from "../kit/dom.js";
import { drawNow } from "../kit/redraw.js";
import { chat, goalText } from "../kit/state.js";
import { act } from "../kit/wire.js";
import { place } from "../parts/entries.js";
import { working } from "../readings/words.js";
import { openChanges } from "../viewers/changes.js";
import { openMap } from "../viewers/shown.js";
import { openStage } from "../viewers/stage.js";

// The line the human sent while the agent was at work, which goes once
// the turn ends, as the window's does: { text, attached }, its words and
// what it hands, as `handing.attached` was when it was sent.
// What the human hands with the line they write: `attached`, the
// pictures Cox keeps, each as coxd answered it on /picture, which go back
// to it with the line as they are; `taking`, the files on their way to
// coxd, one after another, as `going` ends; and `refused`, why coxd kept
// those it did not, each by its name. A chat's own: another chat starts
// with nothing handed.
const nothingHanded = () => ({ attached: [], taking: [], refused: [], going: Promise.resolve() });
let handing = nothingHanded();

compose.changesButton.addEventListener("click", () => openChanges());
compose.mapButton.addEventListener("click", () => openMap({}));
compose.stageButton.addEventListener("click", () => openStage());

// The input under the conversation: the line to send, and Stop while
// the agent is at work. While it is empty, it tells what the chat waits
// for, as the window's does.
function drawCompose(row) {
  const state = chat.state || row.state;
  const busy = working(state);
  compose.stop.hidden = !busy;
  compose.stop.disabled = state === "Stopping";
  compose.line.placeholder = state === "Asking" ? "Answer above first"
    : busy && chat.steers && state === "Busy" ? "Goes into this turn"
    : busy ? "Waits for this turn to end"
      : row.open || row.again ? "Reply" : "This chat cannot start again";
}

// The goal as the input that sets it reads it: `$ ` and a command, or
// words, or nothing to clear it.
function goalOf(text) {
  const line = text.trim();
  if (!line) return null;
  if (line.startsWith("$ ")) return { Command: line.slice(2).trim() };
  return { Words: line };
}

// What a line the agent was not given yet says, with how much the human
// handed with it.
function unreadWords(line) {
  const handed = line.attached || [];
  const pictures = handed.length === 1 ? "1 picture" : `${handed.length} pictures`;
  return [line.text.trim(), handed.length && pictures].filter(Boolean).join(" · ");
}

// A line the human sent that the agent was not given yet, last in the
// conversation, with what takes it back: in the thread a bubble with its
// edge alone, marked as not read, and in a chat a place of the human's
// whose dot is a ring.
function unreadPlace(line) {
  const back = el("button", { type: "button", class: "take-back", onclick: () => takeBack([line.id]) }, "Take back");
  if (chat.thread) {
    return el("div", { class: "msg said unread" },
      el("div", { class: "bubble" }, unreadWords(line)),
      el("div", { class: "receipt" }, "Not read yet", back));
  }
  return place(el("div", { class: "human unread" }, unreadWords(line)), "you waits",
    el("span", {}, "YOU · WAITS FOR THE TURN TO END ", back), true);
}

// Takes back the lines of the ids `lines`, which wait for the turn to
// end: none goes to the agent, what they said is in the input again,
// ahead of what is typed there, and what was handed with them is handed
// with the next line.
function takeBack(lines) {
  const taken = chat.unread.filter((line) => lines.includes(line.id));
  if (!taken.length) return;
  chat.unread = chat.unread.filter((line) => !lines.includes(line.id));
  const said = [...taken.map((line) => line.text), compose.line.value].filter((text) => text.trim());
  compose.line.value = said.join("\n\n");
  grow();
  handing.attached.unshift(...taken.flatMap((line) => line.attached || []));
  drawHanding();
  act({ TakeBack: { key: chat.key, lines: taken.map((line) => line.id) } });
  drawNow();
}

// The tiles of what the human hands, by what each is of, a picture kept
// or a file on its way: a tile made again would load its picture again.
const tiles = new WeakMap();

function tile(of, make) {
  if (!tiles.has(of)) tiles.set(of, make());
  return tiles.get(of);
}

// What the human hands with the line, over the input: the pictures kept,
// each with what takes it away, then those on their way to Cox; why
// those Cox did not keep were refused; and Send, which waits for the
// last to be kept.
function drawHanding() {
  const drawn = handing;
  settle(compose.handing, [
    ...drawn.attached.map((one) => tile(one, () => el("div", { class: "tile" },
      el("img", { src: `/media/${encodeURIComponent(one.image.file)}`, alt: one.label }),
      el("button", {
        type: "button",
        "aria-label": `Take ${one.label} away`,
        onclick: () => {
          drawn.attached.splice(drawn.attached.indexOf(one), 1);
          drawHanding();
        },
      }, "×")))),
    ...drawn.taking.map((file) => tile(file, () => el("div", { class: "tile taking", role: "status" }, `Sending ${file.name}`))),
  ]);
  compose.handing.hidden = !compose.handing.firstChild;
  compose.refused.textContent = `Not taken: ${drawn.refused.join("; ")}`;
  compose.refused.hidden = !drawn.refused.length;
  compose.send.disabled = drawn.taking.length > 0;
}

// Sends `file` to coxd to keep as a picture for the line, and holds what
// it answers, which hands it: or says why coxd would not keep it.
async function send(file, into) {
  try {
    const answer = await fetch(`/picture?name=${encodeURIComponent(file.name)}`, {
      method: "POST",
      headers: { "X-Cox": "phone" },
      body: file,
    });
    if (answer.ok) into.attached.push(await answer.json());
    else into.refused.push(`${file.name}: ${await answer.text()}`);
  } catch (_) {
    into.refused.push(`${file.name}: it did not reach Cox`);
  }
  into.taking.splice(into.taking.indexOf(file), 1);
  if (into === handing) drawHanding();
}

// Takes `files` as pictures to hand with the line, one after another, in
// the order the human picked them.
function take(files) {
  const into = handing;
  into.refused = [];
  for (const file of files) {
    into.taking.push(file);
    into.going = into.going.then(() => send(file, into));
  }
  drawHanding();
}

compose.pick.addEventListener("click", () => compose.pictures.click());
compose.pictures.addEventListener("change", () => {
  take([...compose.pictures.files]);
  // So that picking the same file again is a change.
  compose.pictures.value = "";
});
compose.line.addEventListener("paste", (event) => {
  const files = [...event.clipboardData.files];
  if (!files.length) return;
  event.preventDefault();
  take(files);
});

compose.form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const text = compose.line.value.trim();
  const { attached, taking } = handing;
  if (!chat || taking.length || (!text && !attached.length)) return;
  compose.line.value = "";
  grow();
  handing = nothingHanded();
  drawHanding();
  // coxd holds a line its agent does not take now until the turn that
  // runs ends. What it would not take at all is in the input again.
  if (await act({ Submit: { key: chat.key, text, attached } })) return;
  compose.line.value = text;
  grow();
  handing.attached.unshift(...attached);
  drawHanding();
});
// Stopped, the agent is not set to work on the lines that wait for the
// turn to end: they are taken back first.
compose.stop.addEventListener("click", () => {
  if (!chat) return;
  takeBack(chat.unread.map((line) => line.id));
  act({ Stop: { key: chat.key } });
});
compose.goalButton.addEventListener("click", () => {
  if (!chat) return;
  compose.goal.hidden = !compose.goal.hidden;
  if (!compose.goal.hidden) {
    compose.goalLine.value = goalText(chat.goal) || "";
    compose.goalLine.focus();
  }
});
compose.goal.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (chat && await act({ SetGoal: { key: chat.key, goal: goalOf(compose.goalLine.value) } })) {
    compose.goal.hidden = true;
  }
});
// The line grows with what is written in it, up to a few lines.
function grow() {
  compose.line.style.height = "auto";
  compose.line.style.height = `${Math.min(compose.line.scrollHeight, 160)}px`;
}
compose.line.addEventListener("input", () => {
  grow();
  drawCommands();
});

// The name of a command being written in the word that ends at `cursor`,
// if the word is `/` and the start of a name, anywhere in the line, as
// the window's `naming` finds it: where the word is, and what of the name
// is written before the cursor. Null for a word that is not.
function naming(line, cursor) {
  const before = line.slice(0, cursor);
  const start = before.search(/\S*$/);
  const word = before.slice(start);
  if (!word.startsWith("/")) return null;
  const query = word.slice(1);
  // A path, as `/usr/bin`, is no command's name.
  if (query.includes("/")) return null;
  // The rest of the word goes too, when the cursor is inside it.
  const gap = line.slice(cursor).search(/\s/);
  return { start, end: gap < 0 ? line.length : cursor + gap, query };
}

// The commands of `commands` whose name can start with `query`, what of
// a name is written after its `/`, the best first, as the window's list
// over its input finds them: those whose name starts with it, then those
// whose name has it, then those whose description has it, whatever its
// case.
function matching(commands, query) {
  const lower = query.toLowerCase();
  const rank = (command) => {
    const name = command.name.toLowerCase();
    if (name.startsWith(lower)) return 0;
    if (name.includes(lower)) return 1;
    if ((command.description || "").toLowerCase().includes(lower)) return 2;
    return null;
  };
  // The sort is stable: the agent's order stays within a rank.
  return commands
    .map((command) => [rank(command), command])
    .filter(([fit]) => fit !== null)
    .sort((one, other) => one[0] - other[0])
    .map(([, command]) => command);
}

// `line` with the command `name` at its start, ready for its input, and
// where its cursor goes, as the window's `taken` puts it: the name being
// written in `named` leaves the line, with the gap before it, and the
// command of `commands` the line started with, if it did, gives way, as
// the agent runs the command a line starts with and no other.
function taken(line, named, name, commands) {
  const before = line.slice(0, named.start).replace(/\s$/, "");
  const rest = before + line.slice(named.end);
  const first = rest.split(/\s/, 1)[0];
  const started = commands.some((command) => `/${command.name}` === first);
  const lead = started ? first.length : 0;
  const gone = rest.length - rest.slice(lead).trimStart().length;
  const command = `/${name} `;
  return {
    line: command + rest.slice(gone),
    cursor: command.length + Math.max(before.length - gone, 0),
  };
}

// The list over the input of the agent's commands the word at the cursor
// can go on to name, as the window's: each by its name, with what to
// write after it and what it does. A tap puts the command at the start of
// the line, ready for its input, which closes the list.
function drawCommands() {
  const line = compose.line.value;
  const named = chat && !compose.form.hidden ? naming(line, compose.line.selectionStart) : null;
  const fits = named ? matching(chat.commands, named.query) : [];
  compose.commands.hidden = !fits.length;
  compose.commands.replaceChildren(...fits.map((command) => el("button", {
    type: "button",
    class: "command",
    role: "option",
    // The line keeps the keyboard, as the tap goes to the list.
    onmousedown: (event) => event.preventDefault(),
    onclick: () => {
      const took = taken(line, named, command.name, chat.commands);
      compose.line.value = took.line;
      compose.line.setSelectionRange(took.cursor, took.cursor);
      grow();
      compose.line.focus();
      drawCommands();
    },
  },
  el("span", { class: "name" }, el("span", { class: "slash" }, `/${command.name}`),
    command.hint ? el("span", { class: "hint" }, command.hint) : null),
  command.description ? el("span", { class: "what" }, command.description) : null)));
}
// The list follows the cursor, as it moves without the line changing.
document.addEventListener("selectionchange", () => {
  if (document.activeElement === compose.line) drawCommands();
});

// Has the page hold `next` as its `handing`, for a module other than this
// one, which alone assigns it.
function setHanding(next) {
  handing = next;
}

export { drawCommands, drawCompose, drawHanding, grow, handing, nothingHanded, setHanding, unreadPlace };
