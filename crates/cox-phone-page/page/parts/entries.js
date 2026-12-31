// The entries of a conversation, each drawn as the window draws it: what
// was said, the work between, what the agent asks, and what it showed.

import { el } from "../kit/dom.js";
import { redraw } from "../kit/redraw.js";
import { chat, contents, opened } from "../kit/state.js";
import { act } from "../kit/wire.js";
import { codeLine } from "./code.js";
import { keepLaid, laidAt, laidOut } from "./command.js";
import { cardHead, flip, line } from "./lines.js";
import { firstLine, markdown, shorten } from "./markdown.js";
import { aboutProposal, buttons, checks, choose, gathered, iconProposal, keep, nameProposal, projectProposal } from "./proposals.js";
import { PAGES_SHOWN, pageShownRow, shownRow } from "./shown.js";
import { kindOf } from "../readings/bubbles.js";
import { standsWords } from "../readings/queue.js";
import { progress, working } from "../readings/words.js";

// One place of the conversation, on the line down its left: `node`, and
// a dot of `who` where they start, named `name` over it, or the amber dot
// of what asks the human.
function place(node, who, name, starts) {
  return el("div", { class: starts ? "place starts" : "place" },
    who ? el("span", { class: `tdot ${who}` }) : null,
    name ? el("div", { class: "label" }, name) : null,
    node);
}

// What the chats the agent opened reported, each under its name and how
// it stands: what it last said, and how CI ended on its pull requests.
// What Cox tells the agent with them is not drawn.
function reported(reports) {
  return el("div", { class: "reports" }, ...reports.map((report) => reportOf(report)));
}

// What one chat reported, under its name and how it stands, with `more`
// beside them.
function reportOf(report, ...more) {
  return el("div", { class: "report" },
    el("div", { class: "report-head" },
      el("span", { class: "name" }, report.name),
      el("span", { class: "stands" }, standsWords(report)),
      more),
    report.said ? markdown(report.said) : null,
    ...(report.ci || []).map((line) => el("div", { class: "cox-line" }, line)));
}

// What the entry at `at`, of `kind`, holding `value`, shows.
function entryNode(at, kind, value, asks) {
  if (PAGES_SHOWN[kind]) return pageShownRow(kind, value);
  switch (kind) {
    case "human":
      return el("div", { class: "human" }, value);
    case "cox":
      return el("div", { class: "cox-line" }, value);
    case "reports":
      return reported(value.of);
    case "attached":
      return handed(value);
    case "on_step":
      return el("p", { class: "note" }, `on the plan's step: ${value.text}`);
    case "reply":
      return markdown(value);
    case "thought":
      return thought(at, value);
    case "plan":
      return planLine(at, value);
    case "plan_changed":
      return el("div", { class: "plan-changed" }, el("div", { class: "label" }, "Plan changed"), driftList(value));
    case "media":
      return media(value);
    case "shown":
      return shownRow(value);
    case "permission":
      return permission(at, value, asks);
    case "question":
      return question(at, value, asks);
    case "name_proposal":
      return nameProposal(value, at);
    case "about_proposal":
      return aboutProposal(value, at);
    case "icon_proposal":
      return iconProposal(value, at);
    case "project_proposal":
      return projectProposal(value, at);
    case "keep":
      return keep(value, at);
    case "commits":
      return el("div", { class: "chips" }, value.map((one) =>
        el("span", { class: "chip" }, el("code", {}, one.id.slice(0, 7)),
          el("span", {}, one.amended ? `amended ${one.subject}` : one.subject))));
    case "checks":
      return checks("Turn end", value);
    case "event":
      return checks(value.on.replace(".", " "), value.checks);
    case "note":
    case "compacted":
    case "aside":
      return el("p", { class: "note" }, value);
    case "switched":
      return el("p", { class: "note" }, `Switched from ${value.from} to ${value.to}.`);
    case "login":
      return el("div", { class: "card-ask" },
        cardHead("?", "Log in", value.chosen === null ? "waiting for you" : null),
        value.failed ? el("p", { class: "why" }, value.failed) : null,
        el("ul", { class: "steps-list" }, value.options.map((option, index) =>
          el("li", {}, el("span", { class: "state" }, value.chosen === index ? "✓" : `${index + 1}`), option.name))),
        value.chosen === null ? el("p", { class: "hint" }, "Log in on the Mac.") : null);
    default:
      return null;
  }
}

// The place of the permission request or the question the agent waits
// on the human to answer, while it does, or -1: the agent asks one thing
// at a time, so it is the last asked, wherever notes Cox added since put
// it.
function askedAt(chat) {
  if (chat.state !== "Asking") return -1;
  const at = Math.max(lastIndexOf(chat.entries, "permission"), lastIndexOf(chat.entries, "question"));
  if (at < 0) return -1;
  const [kind, value] = kindOf(chat.entries[at]);
  const open = kind === "question" ? value.answer : value.chosen;
  return open === null || open === undefined ? at : -1;
}

function lastIndexOf(entries, kind) {
  for (let at = entries.length - 1; at >= 0; at--) {
    if (entries[at] && kindOf(entries[at])[0] === kind) return at;
  }
  return -1;
}

// The mark of how a call goes, as the window's: a ring while it runs,
// then a dot, in the accent once done, or in red when it failed.
function mark(result) {
  if (result === null || result === undefined) return el("span", { class: "mark" });
  if (result === "completed") return el("span", { class: "mark done" });
  if (result === "failed") return el("span", { class: "mark failed" });
  return el("span", { class: "mark stopped" });
}

// A call's title, short, as its chip names it in the window: each path
// in it by its last part.
function short(title) {
  return title.split(/\s+/).filter(Boolean).map((word) => {
    const bare = word.replace(/^`+|`+$/g, "");
    const cut = bare.lastIndexOf("/");
    return /^[\p{L}\p{N}/._\-~@+]+$/u.test(bare) && cut >= 0 && cut < bare.length - 1 ? bare.slice(cut + 1) : bare;
  }).join(" ");
}

// The agent's work, one entry after another, under a line that names it
// where it starts, `name`, counts its steps and tells how far its plan
// has gone: closed, each call as a chip, which opens the call's line
// under the chips, and the last thought; open, each entry on its line.
function work(first, group, name) {
  const key = `work-${first}`;
  const open = opened.has(key);
  const calls = [];
  group.forEach(([kind, value], offset) => { if (kind === "tool_call") calls.push([first + offset, value]); });
  const thoughts = group.filter(([kind]) => kind === "thought");
  const plans = group.filter(([kind]) => kind === "plan");
  const told = name ? [name] : [];
  if (calls.length) told.push(`${calls.length} ${calls.length === 1 ? "STEP" : "STEPS"}`);
  else if (thoughts.length) told.push(`${thoughts.length} ${thoughts.length === 1 ? "THOUGHT" : "THOUGHTS"}`);
  if (plans.length) told.push(`PLAN ${progress(plans[plans.length - 1][1])}`);
  const header = el("button", { type: "button", class: "work-head label", onclick: () => flip(key) },
    told.join(" · "), el("span", {}, open ? "▾" : "▸"));
  const body = [];
  if (open) {
    group.forEach(([kind, value], offset) => {
      const at = first + offset;
      if (kind === "tool_call") body.push(call(at, value));
      else if (kind === "thought") body.push(thought(at, value));
      else body.push(planLine(at, value));
    });
  } else {
    if (calls.length) {
      body.push(el("div", { class: "chips" }, calls.map(([at, value]) => {
        const how = value.result === "failed" ? "failed" : value.result === "cancelled" ? "stopped" : "";
        return el("button", {
          type: "button",
          class: `chip ${how} ${opened.has(`call-${at}`) ? "open" : ""}`,
          onclick: () => flip(`call-${at}`),
        }, mark(value.result), el("span", {}, value.about ?? short(value.title)));
      })));
      for (const [at, value] of calls) if (opened.has(`call-${at}`)) body.push(call(at, value));
    }
    const last = group.map(([kind, value], offset) => [kind, first + offset, value]).filter(([kind]) => kind === "thought").pop();
    if (last) body.push(thought(last[1], last[2]));
  }
  return el("div", { class: "work" }, header, body);
}

// A tool call on its line, as the window's: how it went, its title, and
// what it showed, which opens under it, from the start for one that failed.
function call(at, value) {
  const key = `content-${at}`;
  const marks = { completed: ["✓", "var(--accent)"], failed: ["✗", "var(--failed)"], cancelled: ["–", "var(--dim)"] };
  const [sign, color] = marks[value.result] || ["●", "var(--link)"];
  // What a command that runs shows may be only what it is for, which its
  // line says: coxd tells once the command came into view.
  const known = contents.get(at);
  const opens = value.command && known && known.content ? known.content.length > 0 : value.shows > 0;
  if (value.result === "failed" && !opened.has(`seen-${key}`)) {
    opened.add(`seen-${key}`);
    opened.add(key);
  }
  return el("div", { class: "call" },
    line(key, sign, color, value.command ? value.about ?? "Command" : value.title, null, opens),
    value.command ? commandAt(at, value.title) : null,
    opens && opened.has(key) ? shownAt(at) : null);
}

// The command `line` of the entry at `at`, laid out once coxd told it,
// and as it is until then: coxd is asked once it comes into view, as the
// commands of a long turn, opened, are many.
function commandAt(at, line) {
  const command = laidAt(chat.kept, at, line);
  const node = command ? laidOut(command, `command-${at}`, false) : el("div", { class: "laid" }, el("div", { class: "raw" }, line));
  if (contents.has(at)) return node;
  const { kept } = chat;
  const seen = new IntersectionObserver((now) => {
    if (!now.some((one) => one.isIntersecting)) return;
    seen.disconnect();
    if (chat && chat.kept === kept) showsAt(at);
  });
  seen.observe(node);
  return node;
}

// The call the permission request `asked`, at `at`, is of, if it runs a
// command and the page holds it.
function commandCall(asked, at) {
  for (let before = at - 1; before >= 0; before--) {
    const [kind, value] = chat.entries[before] ? kindOf(chat.entries[before]) : [];
    if (kind === "tool_call" && value.id === asked.id) return value.command ? value : null;
  }
  return null;
}

// What the entry at `at` shows, as coxd tells it, and a hint while it
// comes.
function shownAt(at) {
  const known = showsAt(at);
  return known.content ? known.content.map(content).filter(Boolean) : el("p", { class: "hint" }, "Reading…");
}

// What coxd told the entry at `at` shows, as `content` once it did: asked
// for the first time it is drawn.
function showsAt(at) {
  const known = contents.get(at);
  if (!known) {
    const asked = {};
    contents.set(at, asked);
    const { key, kept } = chat;
    fetch(`/content?kept=${kept}&at=${at}`)
      .then((answer) => (answer.ok ? answer.json() : { content: [] }))
      .catch(() => null)
      .then((told) => {
        // The command stays as it was, though what it shows changed since.
        if (told) keepLaid(kept, at, told.command);
        if (contents.get(at) !== asked || !chat || chat.key !== key) return;
        // Asked again as it is drawn next, when coxd could not be reached:
        // the page draws again once it is.
        if (!told) {
          contents.delete(at);
          return;
        }
        asked.content = told.content || [];
        redraw();
      });
    return asked;
  }
  return known;
}

// What the agent thought, as an aside: its start, in italics, which a tap
// opens to all of it, open while it arrives.
function thought(at, text) {
  const key = `thought-${at}`;
  const arriving = working(chat.state) && at === chat.entries.length - 1;
  const open = opened.has(key) || arriving;
  return el("div", { class: "thought", onclick: () => flip(key) },
    open ? "Thinking" : shorten(firstLine(text), 120),
    open ? el("div", { class: "full" }, text) : null);
}

// The plan the agent worked to, on a line that tells how far it went,
// opening to its steps.
function planLine(at, steps) {
  const key = `plan-${at}`;
  return el("div", { class: "call" },
    line(key, "≡", null, `Plan ${progress(steps)}`, null, true),
    opened.has(key) ? stepsList(steps) : null);
}

function stepsList(steps) {
  const marks = { completed: "✓", in_progress: "●", pending: "○" };
  return el("ul", { class: "steps-list" }, steps.map((step) =>
    el("li", { class: step.state }, el("span", { class: "state" }, marks[step.state] || ""), step.text)));
}

function content(one) {
  const [kind, value] = kindOf(one);
  if (kind === "text") return value.trim() ? el("pre", {}, value) : null;
  if (kind === "diff") {
    return el("div", { class: "diff" },
      el("div", { class: "path" }, value.path),
      value.lines.map((line, n) => {
        const [how, text] = kindOf(line);
        if (how === "skipped") return el("div", { class: "skipped" }, `⋯ ${text} lines`);
        const sign = how === "added" ? "+ " : how === "removed" ? "- " : "  ";
        return el("div", { class: how }, sign, codeLine(text, value.colors?.[n], value.words?.[n]));
      }));
  }
  return null;
}

// How the plan differs from the one the human left the agent to: the
// steps it added, in amber, as what it decided on its own, and those it
// removed, dimmer.
function driftList(changed) {
  const steps = [
    ...changed.added.map((step) => el("li", { class: "added" }, el("span", { class: "state" }, "+"), step)),
    ...changed.removed.map((step) => el("li", { class: "removed" }, el("span", { class: "state" }, "−"), step)),
  ];
  if (!steps.length) steps.push(el("li", { class: "removed" }, el("span", { class: "state" }, "="), "The plan is back to the one the line started with."));
  return el("ul", { class: "steps-list" }, steps);
}

// What the human answered a permission request, `asked`, or the chat's
// setup in their place, as its line says it.
function permissionSaid(asked) {
  const chosen = asked.chosen === null || asked.chosen === undefined ? "no answer" : asked.options[asked.chosen];
  return asked.by_setup ? `${chosen}, as the chat is set up` : chosen;
}

// A permission request: while the agent waits on it, the amber card with
// what triggers gathered, what it shows and its options, which answer it
// in the chat `whose` (see `act`); answered, its line, which opens to
// what was asked.
function permission(at, asked, asks, whose = chat) {
  if (asks) {
    const gathering = (asked.gathered || []).some((check) => check.state === "running");
    const tag = gathering ? "gathering" : "waiting for you";
    return el("div", { class: "card-ask" },
      whatAsked(at, asked, tag, whose),
      el("div", { class: "answers options" }, asked.options.map((option, index) =>
        el("button", { type: "button", class: index === 0 ? "first" : null, onclick: (event) => choose(event, index, whose) },
          `${index + 1} · ${option}`))));
  }
  const answer = permissionSaid(asked);
  const key = `content-${at}`;
  const found = gathered(asked.gathered);
  // What it shows comes with it while it is not answered, and is asked
  // for once it is.
  const shows = asked.content ? asked.content.map(content).filter(Boolean) : null;
  const more = shows ? shows.length > 0 : asked.shows > 0;
  const runs = commandCall(asked, at);
  const opens = Boolean(runs || found) || more;
  // Drawn while it is open alone, as it has coxd asked for the command.
  const under = () => {
    const shown = runs || (more && !shows) ? shownAt(at) : shows;
    return [runs ? commandAt(at, asked.title) : null, found, shown];
  };
  return el("div", { class: "call" },
    line(key, "?", "var(--asking)", (runs && runs.about) || asked.title, answer, opens),
    opens && opened.has(key) ? under() : null);
}

// What the permission request `asked`, at `at` in the chat `whose`, asks
// for, on its card, whose head says `tag`: the call's title, what
// triggers gathered and what it shows; and, once coxd told the command it
// is of, why the agent runs it, over the command laid out, in place of
// the title.
function whatAsked(at, asked, tag, whose) {
  const node = el("div", { class: "card-asks" });
  const draw = (command, shows) => node.replaceChildren(...[
    command ? cardHead("?", command.about || "Run this command?", tag) : cardHead("?", asked.title, tag),
    command && command.said ? el("div", { class: "said-before" }, `Said before: ${command.said}`) : null,
    command ? laidOut(command, `asks-${whose.kept}-${at}`, true) : null,
    gathered(asked.gathered),
    ...shows.map(content),
  ].filter(Boolean));
  const kept = laidAt(whose.kept, at, asked.title);
  draw(kept, (kept && kept.shows) || asked.content);
  if (kept) return node;
  fetch(`/content?kept=${whose.kept}&at=${at}`)
    .then((answer) => (answer.ok ? answer.json() : null))
    .catch(() => null)
    .then((told) => {
      // A command other than the one the card asks for is never put in
      // its place.
      if (!told || !told.command || told.command.line !== asked.title) return;
      told.command.shows = told.content;
      keepLaid(whose.kept, at, told.command);
      // The card grows over its answers: they stay where they are under
      // the human's finger, if they are in view.
      const foot = () => node.getBoundingClientRect().bottom;
      const was = foot();
      draw(told.command, told.content);
      if (was < window.innerHeight) (node.closest(".body") || window).scrollBy(0, foot() - was);
    });
  return node;
}

// What the human answered of `questions`, as the window's line says it.
function questionSaid(questions, answer) {
  if (answer === null || answer === undefined) return "no answer";
  if (answer === "declined") return "declined";
  const said = questions.map((asked, at) => {
    const picked = answer.given[at] || { chosen: [] };
    const words = picked.chosen.map((index) => asked.options[index] && asked.options[index].label).filter(Boolean);
    if (picked.other) words.push(picked.other);
    return words.length ? words.join(", ") : "skipped";
  });
  return said.length ? said.join("; ") : "answered";
}

// The questions the agent asks: while it waits on them, the amber card of
// each question's options, which a tap answers when it asks one question
// of which the human picks one, and else picks until Send, with a box for
// the human's own words where it takes them, and Decline, all answering
// in the chat `whose` (see `act`); answered, its line.
function question(at, asked, asks, whose = chat) {
  if (!asks) return line(`question-${at}`, "?", "var(--asking)", asked.message, questionSaid(asked.questions, asked.answer), false);
  const byATap = asked.questions.length === 1 && !asked.questions[0].multiple && asked.questions[0].options.length > 0;
  const picks = asked.questions.map(() => new Set());
  const boxes = [];
  const parts = asked.questions.map((one, at) => {
    const options = one.options.map((option, index) => {
      const button = el("button", { type: "button", class: "choice" },
        el("span", {}, byATap ? `${index + 1} · ${option.label}` : option.label),
        option.description ? el("span", { class: "why" }, option.description) : null);
      button.onclick = (event) => {
        if (byATap) return choose(event, index, whose);
        const picked = picks[at];
        if (picked.has(index)) picked.delete(index);
        else {
          if (!one.multiple) picked.clear();
          picked.add(index);
        }
        for (const [other, node] of [...button.parentNode.querySelectorAll(".choice")].entries()) {
          node.classList.toggle("first", picked.has(other));
        }
      };
      return button;
    });
    const box = one.other ? el("input", { type: "text", placeholder: one.options.length ? "Other…" : "Your answer" }) : null;
    boxes.push(box);
    return el("div", { class: "question" },
      one.header ? el("div", { class: "tag" }, one.header) : null,
      one.text ? el("div", {}, one.text) : null,
      el("div", { class: "answers options column" }, options),
      box);
  });
  const given = () => ({ given: asked.questions.map((_, at) => {
    const words = boxes[at] ? boxes[at].value.trim() : "";
    return words ? { chosen: [...picks[at]].sort(), other: words } : { chosen: [...picks[at]].sort() };
  }) });
  const answers = [["Decline", { AnswerQuestion: { key: whose.key, answer: "declined" } }]];
  const card = el("div", { class: "card-ask" }, cardHead("?", asked.message, "waiting for you"), parts);
  if (!byATap) {
    const send = el("button", { type: "button", class: "first" }, "Send");
    send.onclick = () => act({ AnswerQuestion: { key: whose.key, answer: given() } }, whose);
    card.append(el("div", { class: "answers" }, send));
  }
  card.append(buttons(answers, whose));
  return card;
}

// How tall a picture the human handed is drawn, at most, in pixels.
const TALLEST = 240;

// A picture the human handed, `one`, as Cox keeps it, in the room its
// size says, no taller than `tallest`: the page does not jump as it
// loads.
function picture(one, tallest) {
  const [width, height] = one.image.size;
  const scale = Math.min(1, tallest / height);
  return el("img", {
    src: `/media/${encodeURIComponent(one.image.file)}`, alt: one.label, loading: "lazy",
    width: Math.round(width * scale), height: Math.round(height * scale),
  });
}

// What the human handed with a line, `attached`: the pictures, then the
// rest by their names, as the lines of a file handed in the window.
function handed(attached) {
  const pictures = attached.filter((one) => one.image);
  const named = attached.filter((one) => !one.image);
  return el("div", { class: "handed" },
    pictures.length ? el("div", { class: "pictures" }, pictures.map((one) => picture(one, TALLEST))) : null,
    named.length ? el("div", { class: "chips" }, named.map((one) => el("span", { class: "chip" }, el("span", {}, one.label)))) : null);
}

// A picture or a video shown in the conversation, with its caption, or
// where it was shown from.
function media(shown) {
  const source = `/media/${encodeURIComponent(shown.file)}`;
  const seen = shown.kind === "video"
    ? el("video", { src: source, controls: true, playsinline: true, preload: "metadata" })
    : el("img", {
      src: source, alt: shown.caption || shown.from, loading: "lazy",
      // Its size, when Cox knows it, keeps its room while it loads.
      ...(shown.size ? { width: shown.size[0], height: shown.size[1] } : {}),
    });
  return el("figure", { class: "media" }, seen, el("figcaption", {}, shown.caption || shown.from));
}

export { askedAt, commandAt, commandCall, content, driftList, entryNode, lastIndexOf, mark, permission, permissionSaid, place, question, reportOf, shownAt, stepsList, work };
