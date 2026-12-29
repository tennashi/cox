// The icons a map's boxes are drawn with, by the name the map gives
// each: the insides of a 24 by 24 SVG, drawn in strokes.

import { isFunction } from "./owned.js";

export const ICON = {
  person:
    '<circle cx="12" cy="8" r="3.6"/><path d="M4.5 20c.8-4 3.8-6 7.5-6s6.7 2 7.5 6"/>',
  phone:
    '<rect x="7" y="3" width="10" height="18" rx="2.2"/><path d="M11 18h2"/>',
  agent:
    '<path d="M12 3.5l1.9 5.1 5.1 1.9-5.1 1.9L12 17.5l-1.9-5.1L5 10.5l5.1-1.9z"/><path d="M18.5 16l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z"/>',
  folder:
    '<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
  globe:
    '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.6 2.4 3.6 5.3 3.6 8.5s-1 6.1-3.6 8.5c-2.6-2.4-3.6-5.3-3.6-8.5s1-6.1 3.6-8.5"/>',
  android:
    '<rect x="5.5" y="9" width="13" height="10" rx="2.5"/><path d="M8 9a4 4 0 0 1 8 0M8.5 4.5l1.3 2M15.5 4.5l-1.3 2"/>',
  apps:
    '<rect x="3.5" y="5" width="11" height="9" rx="1.8"/><rect x="9.5" y="10" width="11" height="9" rx="1.8"/>',
  run:
    '<circle cx="12" cy="12" r="8.5"/><path d="M10 8.5l5 3.5-5 3.5z"/>',
  download:
    '<path d="M12 4v10M8 10.5l4 4 4-4M5 19.5h14"/>',
  gear:
    '<circle cx="12" cy="12" r="3"/><path d="M12 3.5v2.5M12 18v2.5M3.5 12H6M18 12h2.5M6 6l1.8 1.8M16.2 16.2L18 18M6 18l1.8-1.8M16.2 7.8L18 6"/>',
  box:
    '<path d="M4 8l8-4 8 4v8l-8 4-8-4z"/><path d="M4 8l8 4 8-4M12 12v8"/>',
  window:
    '<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M3.5 9h17"/>',
  layers:
    '<path d="M12 4l8.5 4.5L12 13 3.5 8.5z"/><path d="M3.5 12.5L12 17l8.5-4.5"/>',
  cycle:
    '<path d="M19 12a7 7 0 0 1-12.2 4.7M5 12a7 7 0 0 1 12.2-4.7"/><path d="M17.5 3.5v4h-4M6.5 20.5v-4h4"/>',
  plug:
    '<path d="M9 3.5v4M15 3.5v4M6.5 7.5h11v3a5.5 5.5 0 0 1-11 0zM12 16v4.5"/>',
  store:
    '<ellipse cx="12" cy="6.5" rx="7" ry="2.8"/><path d="M5 6.5v11c0 1.5 3.1 2.8 7 2.8s7-1.3 7-2.8v-11M5 12c0 1.5 3.1 2.8 7 2.8s7-1.3 7-2.8"/>',
  function:
    '<path d="M17 5.2c-2.7-1.1-4.3.1-4.8 2.6l-1.9 8.6c-.5 2.4-1.9 3.4-4.3 2.4M8 11h8"/>',
  route:
    '<path d="M5 5.5h11l3.5 3.2-3.5 3.3H5z"/><path d="M12 3v2.5M12 12v9M9 21h6"/>',
  wrapped:
    '<path d="M7.5 4.5c-2.7 4.6-2.7 10.4 0 15M16.5 4.5c2.7 4.6 2.7 10.4 0 15"/><circle cx="12" cy="12" r="2.6"/>',
  record:
    '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 9.7h16M4 14.3h16M9.5 5v14"/>',
  passed:
    '<path d="M3.5 12h16M15 7.5l4.5 4.5-4.5 4.5"/><path d="M9.5 4.5v4M9.5 15.5v4"/>',
  braces:
    '<path d="M9 4.5c-2 0-2.5 1-2.5 2.5v2c0 1.5-.8 2.5-2 3 1.2.5 2 1.5 2 3v2c0 1.5.5 2.5 2.5 2.5M15 4.5c2 0 2.5 1 2.5 2.5v2c0 1.5.8 2.5 2 3-1.2.5-2 1.5-2 3v2c0 1.5-.5 2.5-2.5 2.5"/>',
  terminal:
    '<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M7.5 10l3 2.5-3 2.5M12.5 15.5h4"/>',
  branch:
    '<circle cx="7" cy="6" r="2.2"/><circle cx="7" cy="18" r="2.2"/><circle cx="17" cy="8" r="2.2"/><path d="M7 8.2v7.6M17 10.2c0 3.5-4 3.5-8.5 6.5"/>',
  net:
    '<circle cx="6" cy="6" r="1.6"/><circle cx="12" cy="6" r="1.6"/><circle cx="18" cy="6" r="1.6"/><circle cx="6" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="18" cy="12" r="1.6"/><circle cx="12" cy="18" r="1.6"/>',
  search:
    '<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/>',
  doc:
    '<path d="M6.5 3.5h7l4 4v13h-11z"/><path d="M13.5 3.5v4h4M9 12h6M9 15.5h6"/>',
  drill:
    '<path d="M14 4h6v6M10 20H4v-6M20 4l-6 6M4 20l6-6"/>',
  shrink:
    '<path d="M14 4v6h6M10 20v-6H4M20 4l-6 6M4 20l6-6"/>',
  server:
    '<rect x="4" y="4" width="16" height="7" rx="1.6"/><rect x="4" y="13" width="16" height="7" rx="1.6"/><path d="M7.5 7.5h.01M7.5 16.5h.01"/>',
  clock:
    '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>',
  chat:
    '<path d="M4.5 6.5a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H10l-4 3.5v-3.5h0a1.5 1.5 0 0 1-1.5-1.5z"/>',
  check:
    '<circle cx="12" cy="12" r="8.5"/><path d="M8.5 12.2l2.4 2.4 4.6-4.8"/>',
  socket:
    '<path d="M5 12h4M15 12h4M9 8.5h6v7H9z"/>',
};

// The icon of what is of the code, by the kind of its node.
const OF = { type: "braces", function: "function" };
// The same of a function's card that is no plain function, by what it says
// it is: a route; what a call makes of functions; an object of them; and
// what a package's names are passed on by.
const SAID = { route: "route", binding: "wrapped", object: "record", "re-exports": "passed" };

/// The icon the node `p` is drawn with: the one the map gives it, or
/// else that of its kind, some of the functions' cards having their own.
export const iconOf = (p) => ICON[p.icon] ?? ICON[(isFunction(p.kind) && SAID[p.code]) || OF[p.kind]] ?? ICON.box;
