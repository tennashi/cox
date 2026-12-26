// What an agent proposes and asks the human to choose: the cards with
// their buttons, and what was gathered for an answer.

import { el } from "../kit/dom.js";
import { chat } from "../kit/state.js";
import { act } from "../kit/wire.js";
import { cardHead, line } from "./lines.js";
import { markdown } from "./markdown.js";

// What the triggers gathered for the human to answer with, each by its
// name, with its headline, its first line, first.
function gathered(list) {
  if (!list || !list.length) return null;
  return el("div", { class: "gathered" }, list.map((check) => {
    let said;
    if (check.state === "running") said = el("p", { class: "hint" }, "Gathering what you need to answer…");
    else if (!check.said) said = el("p", { class: "hint" }, "It said nothing.");
    else {
      const text = check.said.trim();
      const cut = text.indexOf("\n");
      const headline = (cut < 0 ? text : text.slice(0, cut)).trim().replace(/^#+\s*/, "").replace(/^\*\*(.*)\*\*$/, "$1");
      const rest = cut < 0 ? "" : text.slice(cut + 1).trim();
      said = [el("div", { class: "headline" }, headline), rest ? markdown(rest) : null];
    }
    return el("div", { class: "gather" },
      el("span", { class: "check" }, el("span", { class: `mark ${checkMark(check.state)}` }), check.name),
      said);
  }));
}

// Answers what the agent of the chat `whose` asks (see `act`) with the
// option at `index`, once.
function choose(event, index, whose = chat) {
  const row = event.target.closest(".options");
  for (const button of row.querySelectorAll("button")) button.disabled = true;
  act({ Choose: { key: whose.key, index } }, whose).then((done) => {
    if (!done) for (const button of row.querySelectorAll("button")) button.disabled = false;
  });
}

// Buttons that each do a message once, in the chat `whose` (see `act`),
// all of them off while it goes, the first standing out, as the one most
// likely tapped.
function buttons(list, whose = chat) {
  const row = el("div", { class: "answers" });
  for (const [label, message, first] of list) {
    row.append(el("button", {
      type: "button",
      class: first ? "first" : null,
      onclick: () => {
        for (const button of row.querySelectorAll("button")) button.disabled = true;
        act(message, whose).then((done) => {
          if (!done) for (const button of row.querySelectorAll("button")) button.disabled = false;
        });
      },
    }, label));
  }
  return row;
}

// A goal the agent proposed: while the human has not answered it, a card
// in the accent, with why, to set it or let it be; then its line, which
// says what they did.
function proposal(proposed, index) {
  const answers = { set: "set", changed: "changed, and set", dismissed: "let be" };
  if (proposed.answer) {
    return line(`proposal-${index}`, "◎", "var(--link)", `Proposed goal: ${proposed.goal}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("◎", "Proposed goal", "for you to set"),
    el("div", {}, proposed.goal),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Set goal", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// A name the agent proposed for the project: while the human has not
// answered it, a card in the accent, with why, to rename the project so or
// let it be; then its line, which says what they did.
function nameProposal(proposed, index) {
  const answers = { set: "renamed", changed: "renamed", dismissed: "let be" };
  if (proposed.answer) {
    return line(`name-proposal-${index}`, "✎", "var(--link)", `Proposed name: ${proposed.name}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✎", "Proposed name", "for the project, and its folder"),
    el("div", {}, proposed.name),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Rename", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// What the agent proposed the project is: while the human has not
// answered it, a card in the accent, with why, to set it or let it be;
// then its line, which says what they did.
function aboutProposal(proposed, index) {
  const answers = { set: "set", changed: "set", dismissed: "let be" };
  if (proposed.answer) {
    return line(`about-proposal-${index}`, "✎", "var(--link)", `What the project is: ${proposed.about}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✎", "About the project", "each chat is told it first"),
    el("div", {}, proposed.about),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Set", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// An icon the agent proposed for the project: while the human has not
// answered it, a card in the accent that shows it as the rail would, with
// why, to set it or let it be; then its line, which says what they did.
function iconProposal(proposed, index) {
  const answers = { set: "set", changed: "set", dismissed: "let be" };
  if (proposed.answer) {
    return line(`icon-proposal-${index}`, "✎", "var(--link)", `Proposed icon, from ${proposed.from}`, answers[proposed.answer], false);
  }
  const icon = el("img", { src: `/media/${encodeURIComponent(proposed.file)}`, alt: "" });
  return el("div", { class: "card-offer" },
    cardHead("✎", "Proposed icon", "for the project, on the rail"),
    el("div", { class: "proposed-icon" }, el("span", { class: "square" }, icon), el("span", { class: "why" }, proposed.from)),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Set", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// A project the agent proposed to make of the chat: while the human has
// not answered it, a card in the accent, with why, to make it, the chat
// moving into it, or let it be; then its line, which says what they did.
function projectProposal(proposed, index) {
  const answers = { set: "made", changed: "made", dismissed: "let be" };
  if (proposed.answer) {
    return line(`project-proposal-${index}`, "✦", "var(--link)", `Proposed project: ${proposed.name}`, answers[proposed.answer], false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✦", "Proposed project", "this chat moves into it"),
    el("div", {}, proposed.name),
    proposed.why ? el("div", { class: "why" }, proposed.why) : null,
    buttons([
      ["Make project", { AnswerProposal: { key: chat.key, index, answer: "set" } }, true],
      ["Dismiss", { AnswerProposal: { key: chat.key, index, answer: "dismissed" } }],
    ]));
}

// Cox's card asking whether to keep what the chat learned in the wiki, or,
// once answered, its line.
function keep(asked, index) {
  if (asked.kept !== null && asked.kept !== undefined) {
    return line(`keep-${index}`, "✎", "var(--link)", `${asked.why} Keep it in the wiki?`, asked.kept ? "asked to save" : "not now", false);
  }
  return el("div", { class: "card-offer" },
    cardHead("✎", asked.why, "keep it?"),
    el("div", { class: "why" }, "Keep what was learned in the wiki, for the agents of every project to find again?"),
    buttons([
      ["Save to wiki", { AnswerKeep: { key: chat.key, index, keep: true } }, true],
      ["Not now", { AnswerKeep: { key: chat.key, index, keep: false } }],
    ]));
}

function checkMark(state) {
  return { waiting: "waiting", running: "", passed: "done", failed: "found", broken: "failed" }[state];
}

// A check of a turn's end, or of what happened, as the window's chip: a
// ring while it waits or runs, then a dot of how it went.
function checkChip(check) {
  return el("span", { class: `chip ${check.state === "broken" ? "failed" : ""}`, title: check.said || null },
    el("span", { class: `mark ${checkMark(check.state)}` }), el("span", {}, check.name));
}

// What ran as a turn ended, or as something else happened, on a line:
// `title`, then a chip for each.
function checks(title, list) {
  return el("div", { class: "checks" }, el("span", { class: "label" }, title), list.map(checkChip));
}

export { aboutProposal, buttons, checkChip, checks, choose, gathered, iconProposal, keep, nameProposal, projectProposal, proposal };
