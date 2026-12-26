// The agent of a chat and what it lets the human choose of its session,
// in a sheet over the chat.

import { el, shut } from "../kit/dom.js";
import { redraw } from "../kit/redraw.js";
import { chat, listing } from "../kit/state.js";
import { act } from "../kit/wire.js";

// The agent kept as `id`, as coxd last listed the agents, if it is one.
function agentOf(id) {
  return (listing.agents || []).find((one) => one.id === id) || null;
}

// The name of what `row`, of the session's list, is set to.
function chosenName(row) {
  const choice = row.choices.find((one) => one.id === row.value);
  return choice ? choice.name : row.value;
}

// The rows of the session's list for the chat of `row`, as the window's
// list has them: the agent first, whose choices are the agents the chat
// can talk to, those the human turned off left out but its own, then
// each setting of the session. A row is `{ key, name, value, choices,
// says, enabled, choose }`: `says` is what choosing does to the
// conversation, and `choose` chooses a choice by its id, answering
// whether it was done. The agent is chosen only while no turn runs, as
// in the window; a setting while one runs too.
function sessionRows(row) {
  const state = chat.state || row.state;
  const agents = (listing.agents || []).filter((one) => !one.off || one.id === row.agent);
  const agent = agents.length ? [{
    key: "agent",
    name: "Agent",
    value: row.agent,
    choices: agents,
    says: "New session",
    enabled: state === "Idle" || state === "Closed",
    choose: (id) => act({ SwitchAgent: { key: chat.key, agent: id } }),
  }] : [];
  return agent.concat(chat.settings.map((setting) => ({
    key: `setting ${setting.id}`,
    name: setting.name,
    value: setting.value,
    choices: setting.choices,
    says: "Same session",
    enabled: true,
    choose: async (id) => {
      if (!(await act({ Set: { key: chat.key, id: setting.id, value: id } }))) return false;
      setting.value = id;
      return true;
    },
  })));
}

// The agent of the chat of `row` and what its agent lets the human
// choose of its session, as the window's pill lists them, over the chat:
// each on a row (see `sessionRows`), with what it is set to, which a tap
// opens to what it can be set to, under the groups they are listed in; a
// tap on one chooses it and closes the list. A sole setting is open from
// the start.
function openSettings(row) {
  const close = () => shut(viewer);
  const agent = agentOf(row.agent);
  const body = el("div", { class: "files" });
  const viewer = el("div", { id: "settings", role: "dialog", "aria-label": "Session" },
    el("div", { class: "bar" },
      el("button", { type: "button", class: "icon-button", "aria-label": "Back to the chat", onclick: close }, "‹"),
      el("span", { class: "page" }, agent ? `Session · ${agent.name}` : "Session")),
    body);
  document.getElementById("settings")?.remove();
  document.body.classList.add("trying");
  document.body.append(viewer);
  let open = chat.settings.length === 1 ? `setting ${chat.settings[0].id}` : null;
  const draw = () => {
    body.replaceChildren(el("ul", { class: "settings" }, sessionRows(row).map((one) => {
      const opened = one.enabled && open === one.key;
      const head = el("button", {
        type: "button", class: "setting", disabled: !one.enabled, "aria-expanded": opened ? "true" : "false",
        onclick: () => { open = opened ? null : one.key; draw(); },
      },
      el("span", { class: "name" }, one.name),
      el("span", { class: "value" }, chosenName(one)),
      // What choosing does to the conversation, as the window's list says.
      opened ? el("span", { class: "switch" }, one.says) : null,
      el("span", { class: "go" }, opened ? "▾" : "›"));
      if (!opened) return el("li", {}, head);
      const groups = [];
      for (const choice of one.choices) {
        const group = choice.group || "";
        let last = groups[groups.length - 1];
        if (!last || last.name !== group) {
          last = { name: group, choices: [] };
          groups.push(last);
        }
        last.choices.push(choice);
      }
      return el("li", {}, head, groups.map((group) => el("div", { class: "group" },
        group.name ? el("div", { class: "label" }, group.name) : null,
        group.choices.map((choice) => el("button", {
          type: "button",
          class: `choice ${choice.id === one.value ? "chosen" : ""}`,
          onclick: async () => {
            if (choice.id !== one.value && !(await one.choose(choice.id))) return;
            close();
            redraw();
          },
        },
        el("span", { class: "tick" }, choice.id === one.value ? "✓" : ""),
        el("span", { class: "words" }, el("span", {}, choice.name),
          choice.description ? el("span", { class: "why" }, choice.description) : null))))));
    })));
  };
  draw();
}

export { agentOf, chosenName, openSettings };
