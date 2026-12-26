//! How Cox stands, in words, for an agent to read: what the window shows,
//! as the agent would see it on the screen, and what it stands for, which
//! the screen does not say, such as the state a chat is in.

use std::fmt::Write as _;

use cox_core::entry::{MediaKind, Stands};
use cox_core::store::ChatId;
use cox_core::tabs::KeptTab;
use gpui::{App, Focusable as _, Window};

use crate::chat::view::ChatView;
use crate::float::queue::Answered;
use crate::ui::translation::Shown;
use crate::workspace::{Chat, Gives, Workspace};
use coxd::chat::bubbles::Row;
use coxd::chat::conversation::{
    Answer, Attachment, Check, CheckState, Content, Entry, GOAL_TURNS, Proposal, Proposed, State,
    Step, StepState, ToolCallResult,
};
use coxd::daemon::wire::Pill;
use coxd::needs::Needs;

/// The most of a reply, a thought or a note the state tells; the rest is
/// counted.
const TEXT_LENGTH: usize = 2000;

/// How `workspace` stands, with the chat that goes by `chat` told in
/// full, or the chat shown, and the stages' `DevTools` on `devtools`.
#[must_use]
pub fn describe(
    workspace: &Workspace,
    chat: Option<u64>,
    devtools: Option<u16>,
    window: &Window,
    cx: &App,
) -> String {
    let mut told = String::new();
    let _ = writeln!(
        told,
        "Cox {}, process {}, working in {}",
        env!("CARGO_PKG_VERSION"),
        std::process::id(),
        std::env::current_dir().map_or_else(|_| "?".to_owned(), |cwd| cwd.display().to_string())
    );
    if let Some(data) = coxd::storage::root() {
        let _ = writeln!(told, "It keeps what lasts in {}", data.display());
    }
    match coxd::logs::file() {
        Some(file) => {
            let _ = writeln!(told, "This run is kept in {}", file.display());
        }
        None => told.push_str("This run is kept in no file\n"),
    }
    match devtools {
        Some(port) => {
            let _ = writeln!(told, "The stages' pages: DevTools on port {port}");
        }
        None => told.push_str("The stages' pages: no DevTools\n"),
    }
    let bounds = crate::ui::screen::window_bounds(window, cx);
    let _ = writeln!(
        told,
        "The window: {}×{} points at {}, {} on the screen, {} pixels a point; the keyboard is in {}",
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        window.scale_factor(),
        focused(workspace, window, cx)
    );
    let _ = writeln!(
        told,
        "Cox's own chats work in {}",
        workspace.home().display()
    );
    let (set, drawn) = (crate::widths::set(cx), crate::widths::drawn(cx));
    let _ = writeln!(
        told,
        "The chat's panel is {} points wide and the stage's column of tabs {}, unfolded; the human set {} and {}",
        drawn.chat, drawn.column, set.chat, set.column
    );
    if workspace.is_folded() {
        told.push_str("The chat's panel is folded to the window's right edge\n");
    } else if workspace.is_switching() {
        told.push_str("The list of chats is open, over the conversation\n");
    }
    waits(&mut told, workspace, cx);
    standing(&mut told, workspace, window, cx);
    if let Some(settings) = workspace.settings() {
        let _ = writeln!(
            told,
            "The settings are open, the home's input holding {:?}",
            settings.read(cx).input().read(cx).text()
        );
        for line in settings.read(cx).agents().read(cx).described(cx) {
            let _ = writeln!(told, "  {line}");
        }
        for line in settings.read(cx).described(cx) {
            let _ = writeln!(told, "  {line}");
        }
    }
    if let Some(card) = workspace.project_card() {
        for line in card.read(cx).described(cx) {
            let _ = writeln!(told, "{line}");
        }
    }
    if let Some(card) = workspace.new_project_card() {
        for line in card.read(cx).described(cx) {
            let _ = writeln!(told, "{line}");
        }
    }
    if let Some(card) = cx
        .try_global::<crate::ui::translation::Shown>()
        .and_then(|shown| shown.0.as_ref())
    {
        let _ = writeln!(told, "A translation shows: {}", card.read(cx).said());
    }
    told.push('\n');
    list(&mut told, workspace);
    let about = match chat {
        Some(key) => workspace.chat(key),
        None => workspace.shown(),
    };
    match about {
        Some(about) => {
            told.push('\n');
            tell(&mut told, about, workspace, cx);
        }
        None if chat.is_some() => {
            let _ = writeln!(told, "\nThere is no chat {}.", chat.unwrap_or_default());
        }
        None => told.push_str("\nNo chat is shown.\n"),
    }
    told
}

/// The ruler of the standing thread's `float`, at `now`: the span it
/// shows, that it is folded when the human folded it, how many wakes
/// went in it, and each mark, as the mouse resting on it says it, with
/// where it is, for a click, in a window whose title bar is `bar` tall:
/// nowhere while the ruler is folded.
fn ruler(told: &mut String, float: &crate::float::Float, bar: gpui::Pixels, now: &jiff::Zoned) {
    let marks = float.marks();
    let (counts, range) = float.ruler().counts(&marks, now);
    let folded = if float.ruler_folded() { ", folded" } else { "" };
    let _ = writeln!(
        told,
        "  Ruler, {}, {range}{folded}: {counts}",
        float.ruler().span().label()
    );
    for mark in &marks {
        let says = crate::float::ruler::says(mark, now);
        let at = float.mark_at(mark).map_or_default(|at| {
            format!(", at {:.0}, {:.0}", f32::from(at.x), f32::from(at.y + bar))
        });
        let line = says
            .line
            .map_or_default(|line| format!(": {}", text_of(&line)));
        let _ = writeln!(
            told,
            "    {} {} {}, {}{at}{line}",
            says.when,
            says.source,
            text_of(&says.name),
            says.came
        );
    }
}

/// The human's habits, as the standing thread's `float` lists them:
/// whether their panel is folded out, each habit, with the human's words
/// the thread wrote it from when it did, and what the human types there.
fn habits(told: &mut String, float: &crate::float::Float, cx: &App) {
    let _ = writeln!(
        told,
        "  {}, their panel {}",
        float.habits_label(),
        if float.habits_open() {
            "folded out"
        } else {
            "folded away"
        }
    );
    for habit in float.habits() {
        let says = crate::float::habits::says(habit);
        let learned = says
            .learned
            .map_or_default(|said| format!(", learned from {:?}", text_of(said)));
        let _ = writeln!(
            told,
            "    Habit {}{learned}: {}",
            habit.id,
            text_of(says.text)
        );
    }
    if let Some((habit, typed)) = float.habit_edited(cx) {
        let _ = writeln!(told, "    Editing habit {habit}: {typed:?}");
    }
    if let Some(typed) = float.habit_typed(cx) {
        let _ = writeln!(told, "    New habit: {typed:?}");
    }
}

/// The standing thread's queue: how many chats the control in the
/// float's head counts, whether its sheet is open, and each chat in it,
/// with how it stands and, while the sheet is open, how the human
/// answers one that asks.
fn queue(told: &mut String, workspace: &Workspace, cx: &App) {
    let float = workspace.float();
    let queue = float.queue();
    if queue.is_empty() {
        let _ = writeln!(told, "  Queue: empty, with no control in the head");
        return;
    }
    let _ = writeln!(
        told,
        "  {}, its sheet {}:",
        crate::float::queue::label(queue.len()),
        if float.queue_open() {
            "open over the float"
        } else {
            "put away"
        }
    );
    let shown = workspace.beside_float();
    for queued in queue {
        let stands = match &queued.report.stands {
            Stands::Asks(what) => format!("asks {what}"),
            Stands::Works => "at work".to_owned(),
            Stands::Ended => "reported".to_owned(),
        };
        let answered = float
            .answered(queued, shown, cx)
            .map_or("", |answered| match answered {
                Answered::OnCard => ", its card drawn to answer",
                Answered::OnCardToCome => ", its card not here yet",
                Answered::InChatShown => ", its card in the chat shown",
                Answered::InItsChat => ", answered in its chat alone",
            });
        let of = queued
            .project
            .as_ref()
            .map_or_default(|project| format!(" of {project}"));
        let _ = writeln!(
            told,
            "    chat {} {:?}{of}: {stands}{answered}",
            queued.key, queued.report.name
        );
    }
}

/// The standing thread's float: whether it is open, where the float or
/// its pill is drawn, for a click, how the thread stands, and, while the
/// float is open, its input and its conversation.
fn standing(told: &mut String, workspace: &Workspace, window: &Window, cx: &App) {
    let float = workspace.float();
    // A click takes points of the window with its title bar.
    let bar =
        crate::ui::screen::window_bounds(window, cx).size.height - window.viewport_size().height;
    let at = float.drawn().map_or_else(
        || "not drawn yet".to_owned(),
        |at| {
            format!(
                "at {}, {}, {}×{} points",
                f32::from(at.origin.x),
                f32::from(at.origin.y + bar),
                f32::from(at.size.width),
                f32::from(at.size.height)
            )
        },
    );
    let stands = match float.pill() {
        None => "not made yet".to_owned(),
        Some(Pill::Sleeps { next: None }) => "asleep".to_owned(),
        Some(pill) => {
            let says = crate::float::says(pill, &jiff::Zoned::now());
            match pill {
                Pill::Sleeps { .. } => format!("asleep, {says}"),
                Pill::Unseen(_) => format!("{says} unseen"),
                Pill::Asks | Pill::Works => says,
            }
        }
    };
    let _ = writeln!(
        told,
        "The standing thread, {stands}: its float is {}, {at}{}",
        if float.is_open() {
            "open"
        } else {
            "put away to its pill"
        },
        if float.has_keyboard(window, cx) {
            ", with the keyboard"
        } else {
            ""
        }
    );
    // The wakes it booked, as the float lists them under its head.
    let now = jiff::Zoned::now();
    for wake in float.wakes() {
        let _ = writeln!(
            told,
            "  Booked wake {}, due {}: {}",
            wake.id,
            crate::float::due(wake, &now),
            text_of(&wake.why)
        );
    }
    habits(told, float, cx);
    queue(told, workspace, cx);
    if float.is_open() {
        ruler(told, float, bar, &now);
    }
    let Some(view) = float.view().filter(|_| float.is_open()) else {
        return;
    };
    let view = view.read(cx);
    if let Some(waiting) = view.waiting() {
        let _ = writeln!(told, "  Waiting: {waiting}");
    }
    let _ = writeln!(told, "  Input: {:?}", view.input().read(cx).text());
    let entries = view.conversation().entries();
    let _ = writeln!(told, "  Conversation, {} entries:", entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let _ = writeln!(told, "    {} {}", index + 1, describe_entry(entry));
    }
    unread(told, view.conversation());
    bubbles(told, view, &now);
}

/// The rows the float draws the standing thread's conversation as, each
/// by its entries, numbered as the conversation's are: whose it is, the
/// words over what Cox shows for the work behind it, which the float
/// draws nowhere else, whether its details are open, and when it was
/// said, as the float says it under the row, at `now`.
fn bubbles(told: &mut String, view: &ChatView, now: &jiff::Zoned) {
    let entries = view.conversation().entries();
    let rows = view.rows();
    let open = view.details();
    let quiet = view.quiet_shown();
    let _ = writeln!(told, "  Shown as bubbles, {} rows:", rows.len());
    for row in &rows {
        let at = row.entries();
        let of = match at.len() {
            0 => "no entry yet".to_owned(),
            1 => format!("entry {}", at.start + 1),
            _ => format!("entries {}–{}", at.start + 1, at.end),
        };
        let what = match row {
            Row::Said { .. } => "the human's".to_owned(),
            Row::Cox { live, .. } => {
                let mut what = "Cox's".to_owned();
                if let Some(words) = row.summary(entries) {
                    let _ = write!(what, ", under {words:?}");
                }
                if *live {
                    what.push_str(", its turn running");
                }
                if open.is_some() && open == row.details() {
                    what.push_str(", its details open");
                }
                what
            }
            Row::Line { .. } => "a note between".to_owned(),
            Row::Quiet { at } if quiet.iter().any(|(run, _)| run == at) => {
                "wakes that found nothing, opened from the ruler".to_owned()
            }
            Row::Quiet { .. } => "wakes that found nothing, on the ruler alone".to_owned(),
        };
        let said = view
            .said_at(row, now)
            .map_or_default(|said| format!(", said {said}"));
        let _ = writeln!(told, "    {of}: {what}{said}");
    }
}

/// Where the keyboard is, as far as the state can tell.
fn focused(workspace: &Workspace, window: &Window, cx: &App) -> String {
    let Some(focused) = window.focused(cx) else {
        return "nothing".to_owned();
    };
    if workspace.float().has_keyboard(window, cx) {
        return "the standing thread's float".to_owned();
    }
    if let Some(card) = cx.try_global::<Shown>().and_then(|shown| shown.0.as_ref())
        && focused == card.focus_handle(cx)
    {
        return "the translation's card".to_owned();
    }
    if let Some(settings) = workspace.settings().map(|settings| settings.read(cx)) {
        if focused == settings.input().focus_handle(cx) {
            return "the settings' input".to_owned();
        }
        if focused == *settings.words_focus() {
            return format!("the settings' text, {:?} selected", settings.selected());
        }
    }
    if let Some(card) = workspace.new_project_card().map(|card| card.read(cx)) {
        for (input, named) in [
            (card.name_input(), "the new project card's name"),
            (card.about_input(), "the new project card's about"),
            (card.directory_input(), "the new project card's directory"),
        ] {
            if focused == input.focus_handle(cx) {
                return named.to_owned();
            }
        }
    }
    if let Some(card) = workspace.project_card().map(|card| card.read(cx)) {
        if focused == card.name_input().focus_handle(cx) {
            return "the project card's name".to_owned();
        }
        if focused == card.about_input().focus_handle(cx) {
            return "the project card's about".to_owned();
        }
        if focused == card.directory_input().focus_handle(cx) {
            return "the project card's directory".to_owned();
        }
        if let Some((gives, input)) = card.row_input()
            && focused == input.focus_handle(cx)
        {
            return match gives {
                Gives::Remote => "the project card's remote",
                Gives::Name => "the project card's directory's name",
            }
            .to_owned();
        }
    }
    if workspace.keys_in_waits(window, cx) {
        return "the list of what waits".to_owned();
    }
    if crate::vim::Region::of(&window.context_stack()) == crate::vim::Region::Tabs {
        return "the stage's column of tabs".to_owned();
    }
    if workspace.is_folded() && focused == workspace.focus_handle(cx) {
        return "the window, the chat folded away".to_owned();
    }
    let Some(shown) = workspace.shown().and_then(Chat::view) else {
        return if focused == workspace.focus_handle(cx) {
            "the window, which shows no chat".to_owned()
        } else {
            "something else".to_owned()
        };
    };
    let shown = shown.read(cx);
    if focused == shown.input().focus_handle(cx) {
        "the input".to_owned()
    } else if shown
        .goal_input()
        .is_some_and(|input| focused == input.focus_handle(cx))
    {
        "the goal's input".to_owned()
    } else if shown
        .sketch_input()
        .is_some_and(|(input, _)| focused == input.focus_handle(cx))
    {
        "the sketch's input".to_owned()
    } else {
        "the stage, or a chat's name being changed".to_owned()
    }
}

/// What the bell at the head of the rail counts, and, while its list is
/// open, what the list shows: each chat that needs the human, with what,
/// and whether the card it asks on is drawn there.
fn waits(told: &mut String, workspace: &Workspace, cx: &App) {
    let waits = workspace.waits();
    if !workspace.waits_open() {
        if !waits.is_empty() {
            let _ = writeln!(told, "The rail's bell counts {} waiting", waits.len());
        }
        return;
    }
    let _ = writeln!(
        told,
        "The list of what waits is open beside the rail, over the window, {} in it:",
        waits.len()
    );
    for (chat, needs) in waits {
        let project = workspace.projects()[chat.project()].name();
        let how = match needs {
            Needs::Asks => match chat
                .view()
                .map(|view| view.read(cx).conversation().asked_at())
            {
                Some(Some(_)) => "asks, its card drawn to answer",
                _ => "asks, its card not here yet",
            },
            Needs::CutOff => "its turn was cut off, with Open",
            Needs::CiFailed => "CI failed unseen on a pull request it opened, with Open",
        };
        let _ = writeln!(
            told,
            "  chat {} {:?} of {project}: {how}",
            chat.key(),
            chat.name()
        );
    }
}

/// The chats, in the order of the list, under their projects, and which
/// project the rail has chosen.
fn list(told: &mut String, workspace: &Workspace) {
    told.push_str("The chats, as listed:\n");
    let mut project = None;
    for (chat, depth) in workspace.listed() {
        if project != Some(chat.project()) {
            project = Some(chat.project());
            let named = &workspace.projects()[chat.project()];
            let chosen = if workspace.chosen() == chat.project() {
                ", chosen"
            } else {
                ""
            };
            let icon = if named.has_icon() {
                ", with an icon"
            } else {
                ""
            };
            let archived = if named.is_archived() {
                ", archived"
            } else {
                ""
            };
            let _ = writeln!(
                told,
                "  {} ({}){chosen}{icon}{archived}",
                named.name(),
                named.folder().display()
            );
        }
        let indent = "  ".repeat(2 + usize::from(depth));
        let _ = writeln!(told, "{indent}{}", row(chat, workspace));
    }
    if project.is_none() {
        told.push_str("  none\n");
    }
    let archived: Vec<&str> = workspace
        .projects()
        .iter()
        .filter(|project| project.is_archived())
        .map(crate::workspace::Project::name)
        .collect();
    if !archived.is_empty() {
        let _ = writeln!(told, "Archived projects: {}", archived.join(", "));
    }
    if !workspace.archived().is_empty() {
        told.push_str("Archived:\n");
        for chat in workspace.archived() {
            let _ = writeln!(told, "    {}", row(chat, workspace));
        }
    }
}

/// A chat's row of the list, as the state tells it.
fn row(chat: &Chat, workspace: &Workspace) -> String {
    let mut row = format!("chat {} {:?}: {}", chat.key(), chat.name(), stands(chat));
    if workspace
        .shown()
        .is_some_and(|shown| shown.key() == chat.key())
    {
        row.push_str(", shown");
    }
    if chat.is_unread() {
        row.push_str(", unread");
    }
    if chat.is_resolved() {
        row.push_str(", resolved");
    }
    if chat.goal().is_some() {
        row.push_str(", goal");
    }
    if chat.is_sketch() {
        row.push_str(", sketch");
    }
    if let Some(parent) = chat.parent() {
        let _ = write!(row, ", opened by chat {parent}");
    }
    if chat.in_background() {
        let _ = write!(row, ", in the background: {}", background(chat));
    }
    row
}

/// What `chat` runs in the background, each with its kind.
fn background(chat: &Chat) -> String {
    chat.background()
        .iter()
        .map(coxd::daemon::wire::Background::labeled)
        .collect::<Vec<_>>()
        .join("; ")
}

/// How `chat` stands, as its row marks it.
fn stands(chat: &Chat) -> &'static str {
    if !chat.is_open() {
        return "closed";
    }
    match chat.state() {
        State::Idle if chat.in_background() => "at work in the background",
        State::Idle => "idle",
        State::Busy => "busy",
        State::Asking => "asking",
        State::Stopping => "stopping",
        State::Checking => "checking",
        State::Closed => "closed",
    }
}

/// `chat` in full.
fn tell(told: &mut String, chat: &Chat, workspace: &Workspace, cx: &App) {
    let _ = writeln!(told, "Chat {} {:?}:", chat.key(), chat.name());
    let Some(view) = chat.view() else {
        told.push_str("  Not read yet: showing it reads it.\n");
        return;
    };
    let view = view.read(cx);
    let shown = workspace
        .shown()
        .is_some_and(|shown| shown.key() == chat.key());
    let _ = writeln!(told, "  {}", stands(chat));
    if chat.in_background() {
        let _ = writeln!(told, "  In the background: {}", background(chat));
    }
    if !shown {
        told.push_str("  Not shown: its input and stage are as they were left.\n");
    }
    if let Some(waiting) = view.waiting() {
        let _ = writeln!(told, "  Waiting: {waiting}");
    }
    let _ = writeln!(told, "  Input: {:?}", view.input().read(cx).text());
    told.push_str(&handed(view));
    if let Some(input) = view.goal_input() {
        let _ = writeln!(told, "  Goal input, open: {:?}", input.read(cx).text());
    }
    if let Some((input, sketch)) = view.sketch_input() {
        let _ = writeln!(
            told,
            "  Sketch input, open, from {}: {:?}",
            sketch.name(),
            input.read(cx).text()
        );
    }
    let conversation = view.conversation();
    if let Some(goal) = conversation.goal() {
        let _ = writeln!(
            told,
            "  Goal: {}, turn {} of {GOAL_TURNS}",
            goal.line(),
            goal.turns()
        );
    }
    if let Some(agents) = view.agents() {
        let known = agents.of(Some(view.agent_id()));
        let _ = writeln!(
            told,
            "  Agent {:?} ({}), of {} agents",
            known.name,
            known.id,
            agents.offered_to(view.agent_id()).len()
        );
    }
    for setting in conversation.settings() {
        let chosen = setting
            .chosen()
            .map_or(setting.value.as_str(), |choice| choice.name.as_str());
        let choices: Vec<&str> = setting.choices.iter().map(|c| c.name.as_str()).collect();
        let _ = writeln!(
            told,
            "  Setting {:?}: {chosen:?}, of {}",
            setting.name,
            choices.join(", ")
        );
    }
    tabs(told, view, cx);
    let entries = conversation.entries();
    let _ = writeln!(told, "  Conversation, {} entries:", entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let _ = writeln!(told, "    {} {}", index + 1, describe_entry(entry));
    }
    unread(told, conversation);
}

/// The lines the human sent that the agent of `conversation` was not
/// given yet, if any waits.
fn unread(told: &mut String, conversation: &coxd::chat::conversation::Conversation) {
    let unread = conversation.unread();
    if unread.is_empty() {
        return;
    }
    let _ = writeln!(told, "  Not read yet, {} lines:", unread.len());
    for line in unread {
        let _ = writeln!(told, "    human: {}", text_of(&line.text));
    }
}

/// The stage's folder and its tabs, each with the group the column
/// lists it in, the project's or a chat's, and the branch the column
/// marks it with.
fn tabs(told: &mut String, view: &ChatView, cx: &App) {
    let Some((stage, tabs)) = view.stage().zip(view.tabs(cx)) else {
        told.push_str("  Stage: none\n");
        return;
    };
    let branches = stage.read(cx).branches(cx);
    let _ = write!(
        told,
        "  Stage: {}, of {}; tabs:",
        if view.stage_in_sight(cx) {
            "in sight"
        } else {
            "out of sight"
        },
        stage.read(cx).folder().display()
    );
    if tabs.tabs.is_empty() {
        told.push_str(" none");
    }
    for (index, tab) in tabs.tabs.iter().enumerate() {
        let what = match tab {
            KeptTab::Page { url, title } => format!("page {url} {title:?}"),
            KeptTab::Markdown { path } => format!("markdown {}", path.display()),
            KeptTab::File {
                path,
                lines,
                branch,
            } => {
                let on = branch.as_ref().map_or_else(String::new, |on| {
                    format!(" on branch {}, from Git", on.branch)
                });
                match lines {
                    Some(lines) => format!(
                        "file {}{on} lines {}–{}",
                        path.display(),
                        lines.first,
                        lines.last
                    ),
                    None => format!("file {}{on}", path.display()),
                }
            }
            KeptTab::Files { .. } => "files, no file chosen".to_owned(),
            KeptTab::Changes {
                folder,
                checkouts,
                branches,
            } => {
                let mut what = format!("changes in {}", folder.display());
                for (name, checkout) in checkouts {
                    let _ = write!(
                        what,
                        ", {} in {}",
                        name.as_deref().unwrap_or("its repository"),
                        checkout.display()
                    );
                }
                for (name, branch) in branches {
                    let _ = write!(
                        what,
                        ", {} on branch {branch}",
                        name.as_deref().unwrap_or("its repository")
                    );
                }
                what
            }
            KeptTab::Flow { call } => format!("flow of tool call {call}"),
            KeptTab::Android { device } => format!("android emulator {device}"),
            KeptTab::AndroidDevices => "android devices".to_owned(),
            KeptTab::MacWindow { app, title } => format!("mac window {app} {title:?}"),
            KeptTab::MacWindows => "mac windows".to_owned(),
            KeptTab::Terminal { title } => format!("terminal {title:?}"),
            KeptTab::Diagram { source } => {
                format!("diagram {:?}", source.lines().next().unwrap_or_default())
            }
        };
        let _ = write!(told, " {}. {what}", index + 1);
        match tabs.owner(index) {
            Some(owner) => {
                let _ = write!(told, " in the group of chat {owner}");
            }
            None => told.push_str(" in the project's group"),
        }
        if let Some(Some(branch)) = branches.get(index) {
            let _ = write!(told, ", marked {branch}");
        }
        if index == tabs.shown {
            told.push_str(" (shown)");
        }
        if index + 1 < tabs.tabs.len() {
            told.push(',');
        }
    }
    told.push('\n');
    for (index, offered) in view
        .stage()
        .map_or_default(|stage| stage.read(cx).page_menus(cx))
    {
        let _ = writeln!(told, "  The menu of tab {} offers {offered}", index + 1);
    }
}

/// What the human handed the chat of `view` to go with their next line,
/// a line each: what is attached, how many pictures are on their way,
/// and why what was not taken was not.
pub(super) fn handed(view: &ChatView) -> String {
    let mut told = String::new();
    if !view.attached().is_empty() {
        let _ = writeln!(
            told,
            "  Attached to the next line: {}",
            describe_attached(view.attached())
        );
    }
    match view.arriving() {
        0 => {}
        1 => told.push_str("  1 picture arriving\n"),
        many => {
            let _ = writeln!(told, "  {many} pictures arriving");
        }
    }
    for why in view.refused() {
        let _ = writeln!(told, "  Not attached: {why}");
    }
    told
}

/// What the human handed a chat, each by its chip's name and where it
/// is from, and, for a picture, its size in pixels, its media type and
/// how many bytes the copy Cox keeps holds.
fn describe_attached(attached: &[Attachment]) -> String {
    attached
        .iter()
        .map(|attachment| {
            let mut told = format!("{} ({})", attachment.label, attachment.uri);
            if let Some(picture) = &attachment.picture {
                let (width, height) = picture.size();
                let _ = write!(
                    told,
                    ", a picture {width}×{height} {}",
                    picture.format().mime()
                );
                let bytes = coxd::media::block_of(picture)
                    .and_then(|(path, _)| std::fs::metadata(path).ok())
                    .map(|copy| copy.len());
                if let Some(bytes) = bytes {
                    let _ = write!(told, " {bytes} bytes");
                }
            }
            told
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// One entry of a conversation, on a line, or on more where its text
/// has them.
#[expect(clippy::too_many_lines, reason = "one arm for each kind of entry")]
fn describe_entry(entry: &Entry) -> String {
    match entry {
        Entry::Human(text) if text.trim().is_empty() => "human: (no text)".to_owned(),
        Entry::Human(text) => format!("human: {}", text_of(text)),
        Entry::Attached(attached) => format!("attached: {}", describe_attached(attached)),
        Entry::OnStep(on) => format!("on step {}: {}", on.id, text_of(&on.text)),
        Entry::Cox(text) => format!("cox, in the human's place: {}", text_of(text)),
        Entry::Wake(wake) => {
            let by = match &wake.by {
                cox_core::entry::WokenBy::Schedule { name } => format!("the schedule {name}"),
                cox_core::entry::WokenBy::Booked { .. } => "a wake it booked".to_owned(),
                cox_core::entry::WokenBy::Chats { chats, .. } => {
                    format!("what happened in {chats} of the chats")
                }
            };
            format!("wake, by {by}: {}", text_of(&wake.line))
        }
        Entry::Reports(reports) => {
            let of = reports.of.iter().map(|report| {
                let stands = match &report.stands {
                    cox_core::entry::Stands::Ended => "reported".to_owned(),
                    cox_core::entry::Stands::Works => "at work".to_owned(),
                    cox_core::entry::Stands::Asks(asking) => format!("asks: {asking}"),
                };
                let said = report
                    .said
                    .as_deref()
                    .map_or_else(|| "nothing".to_owned(), text_of);
                format!("\"{}\", {stands}, said: {said}", report.name)
            });
            format!("reports: {}", of.collect::<Vec<_>>().join("; "))
        }
        Entry::Reply(text) => format!("reply: {}", text_of(text)),
        Entry::Thought(text) => format!("thought: {}", text_of(text)),
        Entry::Note(text) | Entry::Compacted(text) | Entry::Aside(text) => {
            format!("note: {}", text_of(text))
        }
        Entry::Switched { from, to } => format!("switched: from {from} to {to}"),
        Entry::Login {
            options,
            failed,
            chosen,
        } => {
            let options: Vec<String> = options
                .iter()
                .enumerate()
                .map(|(index, option)| {
                    let how = if option.terminal.is_some() {
                        ", in a terminal"
                    } else {
                        ""
                    };
                    format!("{}. {}{how}", index + 1, option.name)
                })
                .collect();
            let failed = failed
                .as_ref()
                .map_or_default(|failed| format!("; the agent says: {failed}"));
            let chosen = chosen.map_or("none yet".to_owned(), |chosen| (chosen + 1).to_string());
            format!("login: {}; chosen: {chosen}{failed}", options.join(", "))
        }
        Entry::Question {
            message,
            questions,
            answer,
            ..
        } => {
            let asked: Vec<String> = questions
                .iter()
                .map(|question| {
                    let options: Vec<String> = question
                        .options
                        .iter()
                        .enumerate()
                        .map(|(index, option)| format!("{} {}", index + 1, option.label))
                        .collect();
                    format!(
                        "{}{}: options {}{}{}",
                        question.header.as_deref().unwrap_or("question"),
                        question
                            .text
                            .as_deref()
                            .map_or_default(|text| format!(" ({})", text_of(text))),
                        options.join(", "),
                        if question.multiple { ", several" } else { "" },
                        if question.other {
                            ", or other words"
                        } else {
                            ""
                        },
                    )
                })
                .collect();
            let answer = answer
                .as_ref()
                .map_or("waiting for the answer".to_owned(), |answer| {
                    format!("answered {}", answer.said(questions))
                });
            format!(
                "question {:?}: {}; {answer}",
                text_of(message),
                asked.join("; ")
            )
        }
        Entry::PlanChanged { added, removed } => describe_drift(added, removed),
        Entry::PlanRevised(revision) => describe_revision(revision),
        Entry::Media {
            kind,
            from,
            caption,
            ..
        } => describe_media(*kind, from, caption.as_deref()),
        Entry::Shown {
            path,
            markdown,
            lines,
            ..
        } => match (markdown, lines) {
            (true, _) => format!("shown: {path}, as Markdown"),
            (false, Some((first, last))) => format!("shown: {path}, lines {first}-{last}"),
            (false, None) => format!("shown: {path}"),
        },
        Entry::MapShown { map, at } => {
            let map = map.as_deref().unwrap_or("the first");
            match at.last() {
                Some(at) => format!("map shown: {map}, at {at}"),
                None => format!("map shown: {map}"),
            }
        }
        Entry::TraceShown { trace, step } => match step {
            Some(step) => format!("trace shown: {trace}, at step {step}"),
            None => format!("trace shown: {trace}"),
        },
        Entry::ContractShown { contract, at } => match at {
            Some(at) => format!("contract shown: {contract}, at {at}"),
            None => format!("contract shown: {contract}"),
        },
        Entry::Plan(steps) => describe_plan(steps),
        Entry::ToolCall {
            title,
            content,
            result,
            ..
        } => {
            let result = match result {
                None => "running",
                Some(ToolCallResult::Completed) => "completed",
                Some(ToolCallResult::Failed) => "failed",
                Some(ToolCallResult::Cancelled) => "cancelled",
            };
            format!("tool call {title:?}: {result}{}", contents(content))
        }
        Entry::Permission {
            title,
            content,
            options,
            chosen,
            by_setup,
            gathered,
            ..
        } => {
            let options: Vec<String> = options
                .iter()
                .enumerate()
                .map(|(index, option)| format!("{} {option}", index + 1))
                .collect();
            let gathered = if gathered.is_empty() {
                String::new()
            } else {
                format!("; {}", describe_checks("gathered", gathered))
            };
            let chosen = match chosen {
                Some(chosen) if *by_setup => format!("; Cox chose {}, as set up", chosen + 1),
                Some(chosen) => format!("; chosen {}", chosen + 1),
                None => "; waiting for the choice".to_owned(),
            };
            format!(
                "permission {title:?}: options {}{chosen}{gathered}{}",
                options.join(", "),
                contents(content)
            )
        }
        Entry::Proposal(proposal) => describe_proposal(proposal),
        Entry::Keep { why, chat, kept } => describe_keep(why, *chat, *kept),
        Entry::Commits(commits) => format!(
            "commits: {}",
            commits
                .iter()
                .map(|commit| {
                    let within = commit
                        .repository
                        .as_deref()
                        .map_or_default(|name| format!(" in {name}"));
                    let amending = commit
                        .amended_short()
                        .map_or_default(|amended| format!(", amending {amended}"));
                    format!(
                        "{} {:?}{within} (+{} -{}){amending}",
                        commit.short(),
                        commit.subject,
                        commit.added,
                        commit.removed
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Entry::Checks(checks) => describe_checks("turn end", checks),
        Entry::Event { on, checks } => describe_checks(on, checks),
    }
}

/// A picture or a video shown, of `kind`, from `from`, with `caption`.
fn describe_media(kind: MediaKind, from: &str, caption: Option<&str>) -> String {
    let kind = match kind {
        MediaKind::Image => "picture",
        MediaKind::Video => "video",
    };
    match caption {
        Some(caption) => format!("{kind} shown from {from}: {caption}"),
        None => format!("{kind} shown from {from}"),
    }
}

/// The steps of a plan, each with how it stands.
fn describe_plan(steps: &[Step]) -> String {
    let steps: Vec<String> = steps
        .iter()
        .map(|step| {
            let state = match step.state {
                StepState::Pending => "waiting",
                StepState::InProgress => "under way",
                StepState::Completed => "done",
            };
            format!("[{state}] {}", step.text)
        })
        .collect();
    format!("plan: {}", steps.join("; "))
}

/// The steps the agent added to the plan the human left it to, and those
/// it removed.
fn describe_drift(added: &[String], removed: &[String]) -> String {
    let steps: Vec<String> = added
        .iter()
        .map(|step| format!("+ {step}"))
        .chain(removed.iter().map(|step| format!("- {step}")))
        .collect();
    format!("plan changed: {}", steps.join("; "))
}

/// How the plan changed from the one before it, in a line, then each
/// step that came, went, was reworded or undone.
fn describe_revision(revision: &cox_core::entry::Revision) -> String {
    let steps: Vec<String> = revision
        .added
        .iter()
        .map(|step| format!("+ {step}"))
        .chain(revision.removed.iter().map(|step| format!("- {step}")))
        .chain(
            revision
                .reworded
                .iter()
                .map(|step| format!("~ {} -> {}", step.from, step.to)),
        )
        .chain(revision.undone.iter().map(|step| format!("undone {step}")))
        .collect();
    format!(
        "plan revised: {} ({} -> {}): {}",
        revision.headline(),
        revision.before,
        revision.after,
        steps.join("; ")
    )
}

/// What ran as a turn ended, or as `on` happened, each with how it went.
fn describe_checks(on: &str, checks: &[Check]) -> String {
    let checks: Vec<String> = checks
        .iter()
        .map(|check| {
            let state = match check.state {
                CheckState::Waiting => "waiting",
                CheckState::Running => "running",
                CheckState::Passed => "passed",
                CheckState::Failed => "failed",
                CheckState::Broken => "broken",
            };
            format!("{} {state}", check.name)
        })
        .collect();
    format!("{on}: {}", checks.join(", "))
}

/// What was proposed, and what the human did with it, in a line.
fn describe_proposal(
    Proposal {
        proposed,
        why,
        answer,
    }: &Proposal,
) -> String {
    let (mut line, done) = match proposed {
        Proposed::Goal(goal) => (format!("proposal {goal:?}"), "set"),
        Proposed::Name(name) => (format!("name proposal {name:?}"), "renamed"),
        Proposed::About(about) => (format!("about proposal {about:?}"), "set"),
        Proposed::Icon { file, from } => (format!("icon proposal {from:?} ({file})"), "set"),
        Proposed::Project { name, .. } => (format!("project proposal {name:?}"), "made"),
    };
    let answer = match (proposed, answer) {
        (_, None) => "open",
        (_, Some(Answer::Dismissed)) => "dismissed",
        (Proposed::Goal(_), Some(Answer::Changed)) => "changed and set",
        (_, Some(Answer::Set | Answer::Changed)) => done,
    };
    let _ = write!(line, ", {answer}");
    if let Proposed::Project {
        sketch: Some(sketch),
        sketch_name,
        ..
    } = proposed
    {
        let named = sketch_name.as_deref().unwrap_or_default();
        let _ = write!(line, ", with the sketch {named:?} in {}", sketch.display());
    }
    if let Some(why) = why {
        let _ = write!(line, ": {}", text_of(why));
    }
    line
}

/// Cox's card asking whether to keep in the wiki what a chat learned, at
/// the milestone `why` says, of the chat kept as `chat`, or this one.
fn describe_keep(why: &str, chat: Option<ChatId>, kept: Option<bool>) -> String {
    let kept = match kept {
        None => "open",
        Some(true) => "kept",
        Some(false) => "not now",
    };
    match chat {
        Some(chat) => format!("keep in the wiki, chat {chat}'s, {kept}: {}", text_of(why)),
        None => format!("keep in the wiki, {kept}: {}", text_of(why)),
    }
}

/// What a tool call or a permission request shows, counted.
fn contents(content: &[Content]) -> String {
    if content.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = content
        .iter()
        .map(|content| match content {
            Content::Text(text) => format!("{} characters of text", text.chars().count()),
            Content::Diff { path, lines } => format!("a diff of {path}, {} lines", lines.len()),
        })
        .collect();
    format!("; shows {}", shown.join(", "))
}

/// `text`, with its lines after the first indented under it, and cut
/// where it is long.
fn text_of(text: &str) -> String {
    let text = text.trim_end();
    let mut cut: String = text.chars().take(TEXT_LENGTH).collect();
    let left = text.chars().count().saturating_sub(TEXT_LENGTH);
    if left > 0 {
        let _ = write!(cut, "… ({left} more characters)");
    }
    cut.replace('\n', "\n      ")
}
