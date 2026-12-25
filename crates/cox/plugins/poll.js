// How Cox's own tabs follow what they show: one script the pages share,
// each of which serves it as its own `poll.js`.

/// Follows what `load` reads: calls it now, and again `every`
/// milliseconds after each call ended, so never twice at a time, however
/// slowly it is answered. While `page` is hidden it calls nothing and
/// waits for nothing, and it calls at once when the page shows again:
/// Cox keeps the tabs of every chat open behind the one shown, and each
/// of them asking on its own clock asks more than Cox can answer.
function follow(load, every, page = document) {
  let loading = false;
  let timer = null;
  const turn = async () => {
    timer = null;
    if (loading || page.hidden) return;
    loading = true;
    try {
      await load();
    } catch {
      // The next turn asks again.
    } finally {
      loading = false;
      if (!page.hidden) timer = setTimeout(turn, every);
    }
  };
  page.addEventListener("visibilitychange", () => {
    if (page.hidden) {
      clearTimeout(timer);
      timer = null;
    } else if (timer === null) turn();
  });
  turn();
}
