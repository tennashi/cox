// What the page holds of what coxd told it and of where the human is in
// it: the list of chats, the conversation shown, and the side of the top.
// Another module reads these as they are, and changes one with its
// `set...`, since only the module a name is declared in assigns it.

let listing = null;
// Where each side of the top is: the standing thread's at the top's own
// address.
const SIDES = { thread: "", activity: "#activity", chats: "#chats" };
// The side of the top `hash` names.
function sideOf(hash) {
  return Object.keys(SIDES).find((one) => SIDES[one] === hash) || "thread";
}
// The side of the top that shows, or showed last, as the address has it.
// A chat goes back to it.
let side = /^#kept\//.test(location.hash) ? "activity" : sideOf(location.hash);

// The conversation shown: a chat's, or, `thread`, the standing thread's.
let chat = null; // { thread, kept, key, entries, unread, from, state, steers, title, goal, settings, commands }

// What the human opened of the conversation, folded otherwise, as the
// window keeps it: the work at its first entry, a step, a line.
const opened = new Set();
// What the tool calls and the answered permission requests show, by
// their places in the conversation shown, once coxd told it: the
// conversation comes without it, and the page asks for what one shows as
// the human opens it.
const contents = new Map();
// How many places of the conversation are drawn, the last: a long chat's
// earlier ones are drawn as the human asks for them, as many again each
// time.
const PLACES = 40;
let drawnPlaces = PLACES;

// The chat the address names by the number it is kept by, as `#kept/12`.
function shownKept() {
  const match = /^#kept\/(\d+)$/.exec(location.hash);
  return match ? Number(match[1]) : null;
}

// The key of the chat kept as `kept`, as coxd last listed it.
function keyOf(kept) {
  const row = listing && listing.chats.concat(listing.archived).find((one) => one.kept === kept);
  return row ? row.key : null;
}

// The standing thread, as coxd last listed it, once it did.
function thread() {
  return listing && listing.standing ? listing.standing : null;
}

// Whether the top's first side shows: the standing thread.
function onThread() {
  return shownKept() === null && side === "thread";
}

// How a chat stands, as its dot and in words.
function standing(row) {
  if (!row.open && row.state === "Closed") return { dot: "closed", words: "closed" };
  if (row.state === "Asking") return { dot: "asks", words: "asks you" };
  if (row.unread) return { dot: "unread", words: "turn ended" };
  if (row.state === "Busy" || row.state === "Checking" || row.state === "Stopping") {
    return { dot: "busy", words: row.state === "Checking" ? "checking" : "at work" };
  }
  if (row.state === "Closed") return { dot: "closed", words: "closed" };
  return { dot: "", words: "idle" };
}

// Whether the chat needs the human, as coxd told in the list (`needs`),
// which the Activity puts it under "Needs you" by too, so that the
// head's count, the shelf of those that wait and the Activity agree.
function waits(row) {
  return Boolean(row.needs);
}

// The chats that need the human, those put away too, which do while
// they ask.
function waiting() {
  return listing ? listing.chats.concat(listing.archived).filter(waits) : [];
}

// A goal as the input that sets it reads it: the chat's, as the list
// has it, or as its conversation has it, with the turns it took.
function goalText(goal) {
  if (goal && goal.what) goal = goal.what;
  if (!goal) return null;
  if (goal.Command !== undefined) return `$ ${goal.Command}`;
  return goal.Words;
}

function projectName(index) {
  const project = listing && listing.projects[index];
  if (!project) return "";
  return project.id === null ? "Cox" : project.name;
}

// Has the page hold `next` as its `side`, for a module other than this
// one, which alone assigns it.
function setSide(next) {
  side = next;
}

// Has the page hold `next` as its `chat`, for a module other than this
// one, which alone assigns it.
function setChat(next) {
  chat = next;
}

// Has the page hold `next` as its `drawnPlaces`, for a module other than this
// one, which alone assigns it.
function setDrawnPlaces(next) {
  drawnPlaces = next;
}

// Has the page hold `next` as its `listing`, for a module other than this
// one, which alone assigns it.
function setListing(next) {
  listing = next;
}

export { PLACES, SIDES, chat, contents, drawnPlaces, goalText, keyOf, listing, onThread, opened, projectName, setChat, setDrawnPlaces, setListing, setSide, shownKept, side, sideOf, standing, thread, waiting, waits };
