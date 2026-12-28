// The standing thread's habits: what the human has it keep to, listed
// in a sheet over the page, where they add, change and take away.

import { el, settle, shut } from "../kit/dom.js";
import { closesWith, openSheet } from "../kit/open.js";
import { drawNow } from "../kit/redraw.js";
import { thread } from "../kit/state.js";
import { act } from "../kit/wire.js";

const HABITS_MOST = 30;
const HABIT_MOST = 300;

let habitsNow = { at: "open", fresh: "" };

let habitsReused = new Map();
const habitsRoot = document.createElement("div");
habitsRoot.className = "habits";
let habitArmed = null;

let habitsSheet = null;

function habitsTo(at, more) {
  clearTimeout(habitArmed);
  habitsNow = { at, fresh: habitsNow.fresh, ...more };
  const row = thread();
  if (row) habits(row);
}

function habits(row) {
  if (!row) {
    closeHabits();
    return null;
  }
  const all = row.habits || [];
  if (habitsSheet) {
    habitsSheet.querySelector(".words").textContent = all.length ? `Habits ${all.length}` : "Habits";
    settle(habitsSheet.querySelector(".body"), [habitsRoot]);
    habitList(all);
  }
  return el("button", {
    type: "button",
    class: "pill kept-habits",
    "aria-haspopup": "dialog",
    onclick: () => {
      habitsSheet = openSheet("habits", "Habits");
      drawNow();
    },
  }, "Habits", all.length ? el("span", { class: "count" }, String(all.length)) : null);
}

function closeHabits() {
  if (!habitsSheet) return;
  shut(habitsSheet);
  habitsSheet = null;
  clearTimeout(habitArmed);
  habitsNow = { at: "open", fresh: habitsNow.fresh };
}

function habitRule(text) {
  return text.split(/\s+/).filter(Boolean).join(" ");
}

function habitList(all) {
  const now = habitsNow;
  const gone = (now.at === "editing" || now.at === "removing") && !all.some((habit) => habit.id === now.habit);
  if (gone) {
    habitsNow = { at: "open", fresh: now.fresh };
    habitList(all);
    return;
  }
  const drawn = new Map();
  const reuse = (key, make) => {
    const one = habitsReused.get(key) || make();
    drawn.set(key, one);
    return one;
  };
  const nodes = [];
  for (const habit of all) {
    if (now.at === "editing" && now.habit === habit.id) {
      const form = reuse(`edit ${habit.id}`, () => habitForm(habit));
      form.querySelector("textarea").setAttribute("aria-invalid", String(Boolean(now.duplicate)));
      nodes.push(form);
    } else {
      const armed = now.at === "removing" && now.habit === habit.id;
      nodes.push(reuse(`row ${armed} ${JSON.stringify(habit)}`, () => habitRow(habit, armed)));
    }
  }
  if (all.length < HABITS_MOST) nodes.push(reuse("fresh", () => habitForm(null)));
  habitsReused = drawn;
  settle(habitsRoot, nodes);
  for (const text of habitsRoot.querySelectorAll("textarea")) habitGrow(text);
}

function habitRow(habit, armed) {
  const learned = habit.by && habit.by.Thread;
  return el("div", { class: "habit", "data-habit": String(habit.id) },
    el("p", { class: "text" },
      learned ? el("span", { class: "learned" }, "Learned") : null,
      habit.text),
    el("div", { class: "foot" },
      learned ? el("span", { class: "from" }, `From "${learned.said}"`) : null,
      el("button", {
        type: "button",
        class: "edit",
        onclick: () => {
          habitsTo("editing", { habit: habit.id, text: habit.text });
          const text = habitsRoot.querySelector(".habit-form.editing textarea");
          text.focus();
          text.setSelectionRange(text.value.length, text.value.length);
        },
      }, "Edit"),
      el("button", {
        type: "button",
        class: armed ? "remove armed" : "remove",
        onclick: async () => {
          if (!armed) {
            habitsTo("removing", { habit: habit.id });
            habitArmed = setTimeout(() => {
              if (habitsNow.at === "removing" && habitsNow.habit === habit.id) habitsTo("open");
            }, 4000);
            return;
          }
          habitsTo("open");
          await act({ Habit: { Remove: { habit: habit.id } } });
        },
      }, armed ? "Tap again: Remove" : "Remove")));
}

function habitForm(habit) {
  const now = habitsNow;
  const text = el("textarea", {
    rows: habit ? "1" : "2",
    maxlength: String(HABIT_MOST),
    autocapitalize: "sentences",
    placeholder: habit ? null : "New habit",
    "aria-label": habit ? "Habit" : "New habit",
  });
  text.value = habit ? now.text : now.fresh;
  const send = el("button", { type: "submit", class: "send" }, habit ? "Save" : "Keep");
  send.disabled = !habitRule(text.value);
  text.addEventListener("input", () => {
    if (habit) habitsNow = { ...habitsNow, text: text.value, duplicate: false };
    else habitsNow = { ...habitsNow, fresh: text.value };
    send.disabled = !habitRule(text.value);
    if (habit) text.setAttribute("aria-invalid", "false");
    habitGrow(text);
  });
  return el("form", {
    class: habit ? "habit-form editing" : "habit-form",
    "data-habit": habit ? String(habit.id) : null,
    onsubmit: async (event) => {
      event.preventDefault();
      const said = habitRule(text.value);
      const row = thread();
      const same = ((row && row.habits) || []).find((one) => one.text === said);
      if (!said || [...said].length > HABIT_MOST) return;
      if (!habit) {
        if (same || await act({ Habit: { Keep: { text: said } } })) {
          text.value = "";
          habitsNow = { ...habitsNow, fresh: "" };
          send.disabled = true;
          habitGrow(text);
        }
      } else if (same && same.id !== habit.id) {
        habitsTo("editing", { habit: habit.id, text: text.value, duplicate: true });
      } else if (same || await act({ Habit: { Change: { habit: habit.id, text: said } } })) {
        habitsTo("open");
      }
    },
  },
    text,
    el("div", { class: "foot" },
      habit ? el("button", { type: "button", class: "cancel", onclick: () => habitsTo("open") }, "Cancel") : null,
      send));
}

function habitGrow(text) {
  text.style.height = "auto";
  const borders = text.offsetHeight - text.clientHeight;
  text.style.height = `${text.scrollHeight + borders}px`;
}

closesWith(closeHabits);

export { closeHabits, habits };
