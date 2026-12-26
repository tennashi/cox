// Has the page drawn again, for the parts of it that change what it
// shows: the module that draws the whole page imports them all, so they
// ask here, and it says here what draws. This and `open.js` are the only
// two places where a call goes up from a module to one that imports it.

// The page's one drawing, as the module that draws it all gave it (see
// `drawsWith`): nothing until then.
let drawn = () => {};
// Whether a drawing waits for the browser's next frame.
let drawing = false;

// Has the page drawn with `draw` from now on.
function drawsWith(draw) {
  drawn = draw;
}

// Draws the page again now.
function drawNow() {
  drawn();
}

// Draws the page again with the browser's next frame, once however many
// ask before it.
function redraw() {
  if (!drawing) {
    drawing = true;
    requestAnimationFrame(() => { drawing = false; drawn(); });
  }
}

export { drawNow, drawsWith, redraw };
