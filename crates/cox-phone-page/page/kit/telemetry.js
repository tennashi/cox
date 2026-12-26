// What the page measures of itself and sends to coxd.

// What the page measures of itself, for coxd to send with what it
// measures of its own: how long a cold start, the opening of a chat and
// coming back to the page take, how long a draw takes and when the
// browser has painted it, how long an event takes to parse, how late the
// page's timers fire, and how far the page is wider than the screen.
// Only while coxd tells the page to, as `data-telemetry` on its <html>:
// a page not told measures nothing and posts nothing.
//
// The page posts what it measured to /telemetry every few seconds, and
// as it is put away, as `{"m": [[name, value, label], ...]}`: the name
// coxd's table lists the instrument by for the page, its value, in
// seconds unless the table says otherwise, and the value of its label,
// or "" for none. It uses only what Safari on an iPhone has. It posts
// with `fetch`, kept alive past the page, since coxd takes a POST only
// with the page's own header, which a beacon cannot carry.
const telemetry = (() => {
  const on = document.documentElement.hasAttribute("data-telemetry");
  // The most measurements kept until they are posted: fewer than coxd
  // reads of one report.
  const MOST = 400;
  const EVERY = 5000;
  let queue = [];
  const record = (name, value, label = "") => {
    if (queue.length < MOST) queue.push([name, value, label]);
  };
  // How late a timer of the page's thread fires: the most since the last
  // report, while the page shows.
  const TICK = 200;
  let due = performance.now() + TICK;
  let late = 0;
  const send = () => {
    if (document.visibilityState === "visible") record("lag", late / 1000);
    late = 0;
    if (!queue.length) return;
    const body = JSON.stringify({ m: queue });
    queue = [];
    fetch("/telemetry", {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Cox": "phone" },
      body,
      keepalive: true,
    }).catch(() => {});
  };
  // Calls `then`, with the time, once what was drawn now is on the
  // screen: after the frame that paints it.
  const painted = (then) => requestAnimationFrame(() => setTimeout(() => then(performance.now()), 0));
  // When the first list of chats came, and whether the cold start it
  // ends was told.
  let listedAt = null;
  let coldTold = false;
  // When the first patch of the conversation the page started on came:
  // false once that is told, or the human went elsewhere before it came.
  let coldPatchAt = null;
  // The chat the human went to, until its conversation is drawn: when
  // they did, and when the list and the conversation's first patch came.
  let opening = null;
  // The page coming back from behind another app, until it has drawn
  // what it was told since: when it came back, whether the stream
  // opened and the list came, and when the conversation's patch came,
  // or the word that the page holds it as it is.
  let resuming = null;
  // How wide the page last was told to be, so that each width is told
  // once.
  let wide = "";
  if (on) {
    setInterval(() => {
      const now = performance.now();
      if (document.visibilityState === "visible") late = Math.max(late, now - due);
      due = now + TICK;
    }, TICK);
    setInterval(send, EVERY);
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState !== "hidden") return;
      // What the page was on its way to, it does not reach while put
      // away: none of it is a time the human waited.
      opening = null;
      resuming = null;
      if (coldPatchAt === null) coldPatchAt = false;
      send();
    });
    window.addEventListener("pagehide", send);
    // The browser tells its first contentful paint after the frame, which
    // may be after the first list is drawn, so the page waits to be told.
    // A browser that does not time paints tells none.
    try {
      new PerformanceObserver((list) => {
        for (const paint of list.getEntriesByName("first-contentful-paint")) record("cold", paint.startTime / 1000, "fcp");
      }).observe({ type: "paint", buffered: true });
    } catch (_) {}
  }
  // Where the browser had a file it timed from: its own copy, with
  // nothing asked of coxd, its own copy once coxd said it is as it is,
  // or coxd. Nothing for a browser that does not say how much it read.
  const sourceOf = (entry) => {
    if (typeof entry.transferSize !== "number") return null;
    if (entry.transferSize === 0) return entry.decodedBodySize > 0 ? "cache" : null;
    const same = entry.responseStatus === 304 || entry.transferSize < entry.encodedBodySize;
    return same ? "revalidated" : "network";
  };
  // What a file the browser timed is told as: a script or a stylesheet
  // of the page, whichever of them it is, since the page has many of
  // each, or the window's colors. Nothing for what is no file of the page.
  const fileOf = (path) => {
    if (path === "/theme.css") return "theme.css";
    if (!path.startsWith("/v/")) return null;
    if (path.endsWith(".js")) return "script";
    return path.endsWith(".css") ? "style" : null;
  };
  const tellFile = (entry, file) => {
    const seconds = (entry.responseEnd - entry.startTime) / 1000;
    record("resource", seconds, file);
    const source = sourceOf(entry);
    if (source) record("source", seconds, source);
  };
  const tellColdStart = (drawnAt) => {
    const [navigation] = performance.getEntriesByType("navigation");
    if (navigation) {
      // What the browser timed before the answer's first byte. Safari
      // gives 0 for what did not happen, as a service worker's start with
      // no worker to start and TLS's start over plain HTTP, and for what
      // ended before the page was asked for: none of those is told. For a
      // connection used again it gives each of these the time the fetch
      // began, which tells that none of the start went to them.
      const secure = navigation.secureConnectionStart > 0;
      const before = [
        ["worker", navigation.workerStart],
        ["fetch", navigation.fetchStart],
        ["dns", navigation.domainLookupEnd],
        ["connect", secure ? navigation.secureConnectionStart : navigation.connectEnd],
        ["tls", secure ? navigation.connectEnd : 0],
        ["request", navigation.requestStart],
      ];
      for (const [phase, at] of before) if (at > 0) record("cold", at / 1000, phase);
      record("cold", navigation.responseStart / 1000, "response");
      if (navigation.domContentLoadedEventEnd > 0) record("cold", navigation.domContentLoadedEventEnd / 1000, "dom");
      tellFile(navigation, "document");
    }
    record("cold", listedAt / 1000, "listing");
    record("cold", drawnAt / 1000, "drawn");
    for (const entry of performance.getEntriesByType("resource")) {
      const file = fileOf(new URL(entry.name).pathname);
      if (file) tellFile(entry, file);
    }
  };
  // Tells how far the page, drawn as `view`, is wider than the screen,
  // and how far the browser shrank it to fit, when it is or it did: a
  // page that fits tells nothing.
  const tellWidth = (view) => {
    // Against the width the page is laid out in, not the window's, which
    // a phone that shrinks a wide page to fit says is as wide as the page.
    const over = document.documentElement.scrollWidth - document.documentElement.clientWidth;
    const scale = window.visualViewport ? window.visualViewport.scale : 1;
    const now = `${view} ${over > 1 ? over : 0} ${scale < 0.99 ? scale.toFixed(2) : 1}`;
    if (now === wide) return;
    wide = now;
    if (over > 1) record("overflow", over, view);
    if (scale < 0.99) record("scale", scale, view);
  };
  return {
    // What an event of the stream, `data`, says.
    parsed(data) {
      if (!on) return JSON.parse(data);
      const from = performance.now();
      const told = JSON.parse(data);
      const now = performance.now();
      const kind = told !== null && typeof told === "object" ? Object.keys(told)[0] : undefined;
      record("sse_parse", (now - from) / 1000, String(kind).toLowerCase());
      if (kind === "Listing" && listedAt === null) listedAt = now;
      if (kind === "Patch" && coldPatchAt === null) coldPatchAt = now;
      if (opening && kind === "Listing" && opening.listed === null) opening.listed = now;
      if (opening && kind === "Patch" && opening.patched === null) opening.patched = now;
      if (resuming && kind === "Listing" && !resuming.listed) {
        resuming.listed = true;
        record("resume", (now - resuming.at) / 1000, "listing");
      }
      if (resuming && (kind === "Patch" || kind === "Held") && resuming.patched === null) {
        resuming.patched = now;
        record("resume", (now - resuming.at) / 1000, "patch");
      }
      return told;
    },
    // The human went to a chat, or away from one, from within the page.
    went(toChat) {
      opening = on && toChat ? { at: performance.now(), listed: null, patched: null } : null;
      resuming = null;
      if (coldPatchAt === null) coldPatchAt = false;
    },
    // The page came back from behind another app, and follows the chats
    // again.
    resumed() {
      if (!on) return;
      opening = null;
      resuming = { at: performance.now(), opened: false, listed: false, patched: null };
    },
    // The stream of events opened.
    opened() {
      if (!resuming || resuming.opened) return;
      resuming.opened = true;
      record("resume", (performance.now() - resuming.at) / 1000, "open");
    },
    // A draw of `view`, "home" or "chat", begun at `from`, is done;
    // `came` says whether it drew the conversation of the chat shown.
    drew(view, from, came) {
      if (!on) return;
      record("draw", (performance.now() - from) / 1000, view);
      painted((now) => {
        record("paint", (now - from) / 1000, view);
        tellWidth(view);
      });
      if (!coldTold && listedAt !== null) {
        coldTold = true;
        painted(tellColdStart);
      }
      if (coldPatchAt && came) {
        record("cold", coldPatchAt / 1000, "patch");
        coldPatchAt = false;
        painted((now) => record("cold", now / 1000, "conversation"));
      }
      if (opening && came && opening.patched !== null) {
        const { at, listed, patched } = opening;
        opening = null;
        if (listed !== null) record("open", (listed - at) / 1000, "listing");
        record("open", (patched - at) / 1000, "patch");
        painted((now) => record("open", (now - at) / 1000, "drawn"));
      }
      // Back at a conversation, the page has drawn what it came back to
      // once it drew the patch; at the top, once it drew the list.
      if (resuming && (view === "chat" ? resuming.patched !== null : resuming.listed)) {
        const { at } = resuming;
        resuming = null;
        painted((now) => record("resume", (now - at) / 1000, "drawn"));
      }
    },
  };
})();

export { telemetry };
