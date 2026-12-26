// How the standing thread's queue reads: the chats coxd lists in it, how
// each stands in words, and the entry one asks the human with, among
// those coxd told of its conversation. Which chats are in the queue, and
// in which order, is coxd's to say (`standing.queue` of the list): the
// page reads it and works none of it out. It touches no page, so that
// Node.js runs it as the phone does.

"use strict";

// The chats in the queue of the standing thread `row`, as coxd last
// listed it, in its order: none before it is listed, and none when coxd
// tells no queue, which it does while the queue is empty.
function queueOf(row) {
  return (row && row.queue) || [];
}

// What the queue's control says of the `count` chats in it.
function queueWords(count) {
  return `Queue ${count}`;
}

// Whether a chat asks the human now, as `report` tells how it stands:
// with a card the queue answers, or with what only its own chat answers,
// as a login.
function asksNow(report) {
  return Boolean(report.stands && report.stands.asks);
}

// How a chat stands, as `report` tells it, in words: what it asks the
// human, that it is at work still, or that it reported.
function standsWords(report) {
  if (asksNow(report)) return `Asks · ${report.stands.asks}`;
  return report.stands === "works" ? "At work" : "Reported";
}

// The entry a chat asks the human with, at `ask` of its conversation,
// among `entries`, each with its place, as coxd tells them: a permission
// request or a question that has no answer yet, as its kind and what it
// holds. Null when the entry is not among them, is of another kind, or
// was answered since coxd listed the chat as asking with it.
function askOf(entries, ask) {
  const found = entries.find(([at]) => at === ask);
  const entry = found && found[1];
  if (!entry || typeof entry !== "object") return null;
  if (entry.permission) {
    const { chosen } = entry.permission;
    return chosen === null || chosen === undefined ? ["permission", entry.permission] : null;
  }
  if (entry.question) {
    const { answer } = entry.question;
    return answer === null || answer === undefined ? ["question", entry.question] : null;
  }
  return null;
}

// Whether what `asked` holds changes yet with nothing answered: a
// permission request while a trigger still gathers what the human
// answers it with.
function gathers(asked) {
  if (!asked || asked[0] !== "permission") return false;
  return (asked[1].gathered || []).some((check) => check.state === "running");
}

if (typeof module !== "undefined") module.exports = { queueOf, queueWords, asksNow, standsWords, askOf, gathers };
