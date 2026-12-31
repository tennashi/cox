// What the page asks of coxd for the human: a request, and an act on the
// conversation shown.

import { compose } from "./dom.js";
import { chat } from "./state.js";

// Posts `body` to coxd at `path`, as JSON, from the page itself, and
// gives what it answers.
async function post(path, body) {
  const answer = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Cox": "phone" },
    body: JSON.stringify(body),
  });
  if (!answer.ok) throw new Error(await answer.text());
  return answer;
}

// Does `message` in coxd, as the window would: a ToDaemon, as serde
// writes it, in the chat `whose`, the one shown unless given: `{ kept,
// key }`, and `failed`, where the page says so when coxd would not,
// under the input unless given.
async function act(message, whose = chat) {
  const failed = (whose && whose.failed) || compose.failed;
  failed.hidden = true;
  try {
    await post(whose ? `/act?kept=${whose.kept}` : "/act", message);
    return true;
  } catch (error) {
    failed.textContent = `Not done: ${error.message}`;
    failed.hidden = false;
    return false;
  }
}

export { act, post };
