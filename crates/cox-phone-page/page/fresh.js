// Whether the page is the one coxd serves now, and what loading it again
// keeps: a page on a phone's home screen has no button to load it again,
// and outlives the coxd that served it. Each has a tag of the page's
// files: the page's own, as it was served, and the one coxd tells first
// on each stream. It touches no page, so that Node.js runs it as the
// phone does.

"use strict";

// Where the told tag the page was last loaded again for is kept, and the
// line the human was writing then.
const TRIED = "fresh.tried";
const DRAFT = "fresh.draft";

// Whether to load the page again: when the page whose tag is `own` is
// another than the one coxd `told` the tag of, and was not loaded again
// for that tag yet, as what `storage` answers holds. Without a tag on
// either side, it is not known to be another. Saying yes keeps that tag
// first, so it is said once for a tag while what `storage` answers
// lasts, even when the page loaded again is the same one, as one a
// browser kept. A page that cannot keep the tag is not loaded again,
// since it could not tell that it was.
function loadAgain(storage, own, told) {
  if (!own || !told || own === told) return false;
  try {
    if (storage().getItem(TRIED) === told) return false;
    storage().setItem(TRIED, told);
    return storage().getItem(TRIED) === told;
  } catch (_) {
    return false;
  }
}

// Keeps the `line` the human was writing at `hash`, the page's address,
// in what `storage` answers, for the page loaded again to take back.
function keepDraft(storage, hash, line) {
  try {
    if (line) storage().setItem(DRAFT, JSON.stringify({ at: hash, line }));
    else storage().removeItem(DRAFT);
  } catch (_) {
    // The page is loaded again without the line.
  }
}

// The line kept for the page at `hash`, which is kept no more: null when
// none is, or when it was written at another address.
function takeDraft(storage, hash) {
  try {
    const kept = storage().getItem(DRAFT);
    storage().removeItem(DRAFT);
    const { at, line } = JSON.parse(kept) || {};
    return at === hash && typeof line === "string" ? line : null;
  } catch (_) {
    return null;
  }
}

if (typeof module !== "undefined") module.exports = { loadAgain, keepDraft, takeDraft };
