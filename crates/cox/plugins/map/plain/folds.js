// What is folded on a contract's page, each behind a line that says what
// matters of it. A fold opened stays open as the contract is read again,
// until another contract is shown.

import { el } from "./detail.js";

const opened = new Set();

// A fold named `key`, closed unless it was opened, whose line is `line`
// and which holds `body`, lists and what is in them alike.
export function row(key, line, ...body) {
  const made = el("details", "", el("summary", "", ...line), el("div", "in", ...body.flat(9)));
  made.dataset.fold = key;
  made.open = opened.has(key);
  made.addEventListener("toggle", () => {
    if (made.open) opened.add(key);
    else opened.delete(key);
  });
  return made;
}

// The same with a line of `title`, then `sum`, what it says while closed.
export const fold = (key, title, sum, ...body) => row(key, [el("b", "", title), sum ? el("span", "sum", sum) : null], ...body);

// Folds under each other, in one box.
export const folds = (...all) => el("div", "folds", ...all);

// Opens every fold that `one` is in.
export function open(one) {
  for (let up = one.parentElement?.closest("details"); up; up = up.parentElement?.closest("details")) {
    up.open = true;
    opened.add(up.dataset.fold);
  }
}

// Has the fold `key` open, or shut, when it is drawn next.
export function set(key, open) {
  if (open) opened.add(key);
  else opened.delete(key);
}

export function forget() {
  opened.clear();
}
