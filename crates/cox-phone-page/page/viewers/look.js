// A look at a tab of the Mac's stage that only the window has, over the
// chat: a picture that follows it, which the human taps and types into.

import { el, shut } from "../kit/dom.js";
import { openPage } from "./pages.js";

// How long the page waits to look again at a tab that nothing shows now,
// or whose look was not answered, in milliseconds.
const LOOK_AGAIN = 5000;

// Stops the look at a tab that is open, if one is.
let stopLooking = null;

// Has the human's two fingers on `body` make `picture` in it larger and
// smaller, from as wide as `body` to five times that, around where the
// fingers are, and a double tap go between that width and twice it:
// `body` scrolls over the picture then. Answers what tells how many times
// as wide as `body` the picture is now.
function pinched(body, picture) {
  let zoom = 1;
  let from = null;
  const set = (next, x, y) => {
    const box = body.getBoundingClientRect();
    const across = (body.scrollLeft + x - box.left) / zoom;
    const down = (body.scrollTop + y - box.top) / zoom;
    zoom = Math.min(5, Math.max(1, next));
    picture.style.width = `${zoom * 100}%`;
    body.scrollLeft = across * zoom - (x - box.left);
    body.scrollTop = down * zoom - (y - box.top);
  };
  const apart = ([one, other]) => Math.hypot(one.clientX - other.clientX, one.clientY - other.clientY);
  body.addEventListener("touchstart", (event) => {
    if (event.touches.length === 2) from = { apart: apart(event.touches), zoom };
  }, { passive: true });
  body.addEventListener("touchmove", (event) => {
    if (event.touches.length !== 2 || !from) return;
    event.preventDefault();
    const [one, other] = event.touches;
    set(from.zoom * apart(event.touches) / from.apart, (one.clientX + other.clientX) / 2, (one.clientY + other.clientY) / 2);
  }, { passive: false });
  body.addEventListener("touchend", (event) => { if (event.touches.length < 2) from = null; });
  body.addEventListener("dblclick", (event) => set(zoom > 1 ? 1 : 2, event.clientX, event.clientY));
  return () => zoom;
}

// What draws a tab the page looks at, by how it is seen: where it draws,
// `body`; what it asks of `/stage/look` beside the tab and `seq`, if
// anything; what it makes of an answer, to `draw`, with its `seq`; and
// how it shows nothing.
const LOOKS = {
  // A terminal's last lines, or the lines of a list, of the Mac's
  // windows or of the Android devices: plain, kept at their end unless
  // the human scrolled up.
  text() {
    const text = el("pre", { class: "terminal" });
    const body = el("div", { class: "files" }, text);
    return {
      body,
      asks: () => "",
      read: (answer) => answer.json(),
      draw(told) {
        const tailed = body.scrollHeight - body.scrollTop - body.clientHeight < 32;
        text.textContent = told.lines.join("\n");
        if (tailed) body.scrollTop = body.scrollHeight;
      },
      still: (still) => text.classList.toggle("still", still),
      clear() { text.textContent = ""; },
    };
  },
  // A picture of a page, a Mac window or an Android device, as wide as
  // the view, which two fingers make larger (see `pinched`). It asks for
  // one as wide as it draws it, in the screen's pixels, which coxd keeps
  // to what a phone shows.
  picture(tab) {
    const picture = el("img", { class: "picture", alt: tab.label, hidden: true });
    const body = el("div", { class: "files pictured" }, picture);
    const zoom = pinched(body, picture);
    let address = null;
    const clear = () => {
      if (address) URL.revokeObjectURL(address);
      address = null;
      picture.removeAttribute("src");
      picture.hidden = true;
    };
    return {
      body,
      asks: () => `&width=${Math.round((body.clientWidth || window.innerWidth) * window.devicePixelRatio * zoom())}`,
      read: async (answer) => ({ seq: Number(answer.headers.get("cox-seq")), picture: await answer.blob() }),
      draw(told) {
        const last = address;
        address = URL.createObjectURL(told.picture);
        picture.src = address;
        picture.hidden = false;
        if (last) URL.revokeObjectURL(last);
      },
      still: (still) => picture.classList.toggle("still", still),
      clear,
    };
  },
};

// Shows a tab of the Mac's stage that only the window has over the page,
// as the window shows it now: a terminal's last lines, the Mac's windows
// or the Android devices listed, or a picture of a page, a Mac window or
// an Android device (see `LOOKS`), by how the tab is `seen`. The page looks at it with one request at a time (see
// `/stage/look`), each naming what the one before was told, `seq`, which
// coxd answers once the tab shows something else; it asks nothing while
// the page is hidden, or once the view is closed. The bar says how the
// look stands: `Live`; `Paused`, while it asks nothing, or was not
// answered; `Window closed` and `Not open on Mac`, where no window, or no
// stage of the window, shows the tab now, or the tab shows nothing of
// what it mirrored, which it asks again after a while; and `Tab closed`,
// after which it asks no more. Where nothing shows the tab, the view
// shows nothing of it either, only the bar's label: what the Mac no
// longer shows would read as if it did. A page the phone opens itself,
// at the Mac's own address, has a button for that in the bar.
function openLook(tab, whose) {
  const drawn = LOOKS[tab.seen](tab);
  const body = drawn.body;
  const state = el("span", { class: "state" });
  let seq = 0;
  let asking = null;
  let again = null;
  let over = false;
  const stand = (label) => {
    state.textContent = label;
    state.classList.toggle("live", label === "Live");
    drawn.still(label !== "Live");
    if (label !== "Live" && label !== "Paused") {
      drawn.clear();
      seq = 0;
    }
  };
  const rest = () => {
    clearTimeout(again);
    again = null;
    if (asking) asking.abort();
    asking = null;
  };
  const look = async () => {
    rest();
    if (over) return;
    if (document.visibilityState === "hidden") { stand("Paused"); return; }
    const asked = new AbortController();
    asking = asked;
    const answer = await fetch(`/stage/look?${whose}&tab=${tab.id}&after=${seq}${drawn.asks()}`, { signal: asked.signal })
      .catch(() => null);
    const told = answer && answer.status === 200 ? await drawn.read(answer).catch(() => null) : null;
    const why = answer && answer.status === 409 ? (await answer.json().catch(() => ({}))).why : null;
    if (asking !== asked) return;
    asking = null;
    if (told) {
      seq = told.seq;
      drawn.draw(told);
      stand("Live");
      look();
    } else if (answer && answer.status === 204) {
      stand("Live");
      look();
    } else if (answer && answer.status === 404) {
      over = true;
      stand("Tab closed");
    } else {
      const unseen = { window: "Window closed", stage: "Not open on Mac", kind: tab.seen === "picture" ? "Not open on Mac" : null };
      stand(unseen[why] || "Paused");
      again = setTimeout(look, LOOK_AGAIN);
    }
  };
  const seen = () => {
    if (over) return;
    if (document.visibilityState === "hidden") { rest(); stand("Paused"); return; }
    stand("Live");
    look();
  };
  const stop = () => {
    over = true;
    rest();
    drawn.clear();
    document.removeEventListener("visibilitychange", seen);
    stopLooking = null;
    shut(viewer);
  };
  const tried = tab.opens
    ? el("button", { type: "button", class: "icon-button", "aria-label": "Open on the phone", onclick: () => { stop(); openPage({ name: tab.label, ...tab.opens }); } }, "↗")
    : null;
  const viewer = el("div", { id: "look", role: "dialog", "aria-label": tab.label },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back", onclick: stop }, "‹"),
      el("span", { class: "page" }, tab.label),
      state,
      tried),
    body);
  if (stopLooking) stopLooking();
  stopLooking = stop;
  document.body.classList.add("trying");
  document.body.append(viewer);
  document.addEventListener("visibilitychange", seen);
  stand("Live");
  look();
}

export { openLook };
