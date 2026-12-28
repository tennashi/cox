//! A terminal on a tab of the stage: the human types into it, and a
//! command the agent runs there answers how it went.

use coxd::testing::scratch;
use coxd::testing::waits;

use std::path::PathBuf;
use std::time::Duration;

use cox::stage::tabs::tab::Shows as _;
use cox::stage::terminal::Terminal;
use coxd::agent::mcp::{Ended, Ran};
use coxd::programs::terminal::{Program, Running};
use gpui::{
    Entity, Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext, point, px,
};
use tokio::sync::oneshot;

fn scratch(name: &str) -> PathBuf {
    std::fs::canonicalize(scratch::made(&format!("terminal-{name}"))).unwrap()
}

/// The agent's command, waited for.
type Waiting = oneshot::Receiver<Result<Ran, String>>;

/// Opens a tab running `command` in `cwd`, as the agent asks, with the
/// keyboard in it.
fn run<'a>(
    cx: &'a mut TestAppContext,
    command: &str,
    cwd: &std::path::Path,
) -> (Entity<Terminal>, Waiting, &'a mut VisualTestContext) {
    cx.update(cox::stage::terminal::bind_keys);
    let running = Running::start(Program::Command(command.to_owned()), cwd).unwrap();
    let (answer, waiting) = oneshot::channel();
    let (terminal, cx) = cx.add_window_view(|_, cx| Terminal::new(running, Some(answer), cx));
    cx.update(|window, cx| window.focus(&terminal.focus_handle(cx)));
    cx.run_until_parked();
    (terminal, waiting, cx)
}

/// Lets the terminal go on until `done` holds, which it must before long.
fn wait_until(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    waits::until("what the terminal waited for", || {
        cx.run_until_parked();
        done(cx)
    });
}

/// How the command went, once it says.
fn ran(cx: &mut VisualTestContext, waiting: &mut Waiting) -> Ran {
    let mut ran = None;
    wait_until(cx, |_| {
        ran = waiting.try_recv().ok();
        ran.is_some()
    });
    ran.unwrap().expect("the command started")
}

fn ended(cx: &mut VisualTestContext, terminal: &Entity<Terminal>) -> Option<Ended> {
    terminal.read_with(cx, |terminal, _| terminal.ended())
}

#[gpui::test]
fn a_command_answers_what_it_printed_and_how_it_ended(cx: &mut TestAppContext) {
    let cwd = scratch("ended");
    let (terminal, mut waiting, cx) = run(cx, "pwd; printf 'built\\n'; exit 3", &cwd);

    let ran = ran(cx, &mut waiting);
    assert_eq!(
        ran,
        Ran {
            output: format!("{}\nbuilt", cwd.display()),
            ended: Ended::Exited(3),
        }
    );
    assert_eq!(ended(cx, &terminal), Some(Ended::Exited(3)));
    assert_eq!(
        terminal.read_with(cx, |terminal, _| terminal.title()),
        "pwd; printf 'built\\n'; exit 3"
    );
}

#[gpui::test]
fn the_human_types_into_what_runs(cx: &mut TestAppContext) {
    let cwd = scratch("typed");
    let (_terminal, mut waiting, cx) = run(cx, "head -n 1", &cwd);

    cx.simulate_input("\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}");
    cx.simulate_keystrokes("enter");

    let ran = ran(cx, &mut waiting);
    // The terminal shows the line as typed, then as `head` printed it.
    assert_eq!(
        ran.output,
        "\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}\n\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}"
    );
    assert_eq!(ran.ended, Ended::Exited(0));
}

#[gpui::test]
fn control_c_interrupts_what_runs(cx: &mut TestAppContext) {
    let cwd = scratch("interrupt");
    let (_terminal, mut waiting, cx) = run(cx, "sleep 30", &cwd);

    cx.simulate_keystrokes("ctrl-c");

    let ended = ran(cx, &mut waiting).ended;
    assert!(
        matches!(ended, Ended::Signal(2) | Ended::Exited(130)),
        "{ended:?}"
    );
}

#[gpui::test]
fn a_command_the_agent_stops_waiting_for_is_interrupted(cx: &mut TestAppContext) {
    let cwd = scratch("cancelled");
    let (terminal, waiting, cx) = run(cx, "sleep 30", &cwd);

    drop(waiting);
    wait_until(cx, |cx| {
        cx.executor().advance_clock(Duration::from_secs(1));
        ended(cx, &terminal).is_some()
    });
    assert_ne!(ended(cx, &terminal), Some(Ended::Exited(0)));
}

#[gpui::test]
fn closing_the_tab_answers_what_the_command_printed_so_far(cx: &mut TestAppContext) {
    let cwd = scratch("closed");
    let (terminal, mut waiting, cx) = run(cx, "printf started; sleep 30", &cwd);
    wait_until(cx, |cx| {
        terminal.read_with(cx, |terminal, _| terminal.text()) == "started"
    });

    drop(terminal);
    cx.update(|window, _| window.remove_window());

    assert_eq!(
        ran(cx, &mut waiting),
        Ran {
            output: "started".to_owned(),
            ended: Ended::Closed,
        }
    );
}

#[gpui::test]
fn copies_the_line_the_human_selects(cx: &mut TestAppContext) {
    let cwd = scratch("copied");
    let (terminal, mut waiting, cx) = run(cx, "printf 'first\\nsecond\\n'", &cwd);
    ran(cx, &mut waiting);

    select_first_line(cx);
    assert_eq!(
        terminal
            .read_with(cx, |terminal, _| terminal.selected_text())
            .as_deref(),
        Some("first\n")
    );
    let copy = if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-shift-c"
    };
    cx.simulate_keystrokes(copy);
    assert_eq!(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        Some("first\n")
    );
}

#[gpui::test]
fn hands_and_translates_the_line_the_human_selects(cx: &mut TestAppContext) {
    scratch::data();
    cx.update(cox::chat::hand::bind_keys);
    cx.update(cox::ui::text::translation::bind_keys);
    let cwd = scratch("handed");
    let (_terminal, mut waiting, cx) = run(cx, "printf 'first\\nsecond\\n'", &cwd);
    ran(cx, &mut waiting);
    select_first_line(cx);

    let (hand, translate) = if cfg!(target_os = "macos") {
        ("cmd-l", "cmd-shift-t")
    } else {
        ("ctrl-shift-l", "ctrl-shift-t")
    };
    cx.simulate_keystrokes(hand);
    let handed = cx.update(|_, cx| cox::chat::hand::take(cx));
    assert_eq!(handed.len(), 1);
    assert_eq!(handed[0].uri, "cox://terminal");
    assert_eq!(handed[0].text, "first\n");

    cx.simulate_keystrokes(translate);
    let said = cx.update(|_, cx| {
        let shown = cx.global::<cox::ui::text::translation::Shown>().0.clone();
        shown.map(|card| card.read(cx).said())
    });
    assert!(
        said.as_deref().is_some_and(|said| said.contains("first")),
        "a card translates the line: {said:?}"
    );
}

#[gpui::test]
fn a_drag_held_past_the_top_scrolls_back_and_selects_on(cx: &mut TestAppContext) {
    let cwd = scratch("drag-past");
    let (terminal, mut waiting, cx) = run(cx, "seq 1 2000", &cwd);
    ran(cx, &mut waiting);
    let scrolled_back =
        |cx: &mut VisualTestContext| terminal.read_with(cx, |terminal, _| terminal.scrolled_back());
    assert_eq!(scrolled_back(cx), 0);

    let bounds = cx.debug_bounds("terminal").expect("the terminal is drawn");
    let middle = bounds.center();
    let above = point(middle.x, bounds.top() - px(40.));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(above, MouseButton::Left, Modifiers::none());
    for _ in 0..30 {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
    }
    cx.simulate_mouse_up(above, MouseButton::Left, Modifiers::none());

    let back = scrolled_back(cx);
    assert!(back > 0);
    let selected = terminal
        .read_with(cx, |terminal, _| terminal.selected_text())
        .unwrap_or_default();
    assert!(
        selected.lines().count() > back,
        "{back} lines back: {selected}"
    );
}

/// Three clicks on the first line of the terminal select it.
fn select_first_line(cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds("terminal").expect("the terminal is drawn");
    let first = bounds.origin + point(px(20.), px(10.));
    for click_count in 1..=3 {
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: first,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: first,
            modifiers: Modifiers::none(),
            click_count,
        });
    }
}

/// Runs `command` in `cwd` with no tab, as coxd does while no window is
/// there, on a runtime of its own. When it is not waited for, the agent
/// stops waiting once `command` made the file `started` in `cwd`.
fn run_unseen(command: &str, cwd: &std::path::Path, waits: bool) -> Option<Ran> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (answer, waiting) = oneshot::channel();
    if !waits {
        // The agent stops waiting once the command runs, and the command
        // ends on the interrupt, before it would be hung up on.
        let ran = coxd::programs::terminal::run_unseen(command.to_owned(), cwd, answer);
        let started = cwd.join("started");
        let stops = async {
            while !started.exists() {
                // allow-sleep: polls for the file the command writes as it starts
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            drop(waiting);
        };
        runtime
            .block_on(async {
                tokio::time::timeout(waits::GIVEN_UP, async { tokio::join!(ran, stops) }).await
            })
            .expect("the command ends as no one waits for it");
        return None;
    }
    runtime.block_on(coxd::programs::terminal::run_unseen(
        command.to_owned(),
        cwd,
        answer,
    ));
    Some(
        runtime
            .block_on(waiting)
            .unwrap()
            .expect("the command started"),
    )
}

#[test]
fn a_command_no_window_shows_answers_as_one_on_a_tab() {
    let cwd = scratch("unseen");
    assert_eq!(
        run_unseen("pwd; printf 'built\\n'; exit 3", &cwd, true),
        Some(Ran {
            output: format!("{}\nbuilt", cwd.display()),
            ended: Ended::Exited(3),
        })
    );
}

#[test]
fn a_command_no_window_shows_is_interrupted_once_no_one_waits() {
    let cwd = scratch("unseen-cancelled");
    run_unseen("touch started; sleep 30", &cwd, false);
}

/// A terminal tells when its program ends, for the stage to close a
/// shell's tab and leave insert mode; a shell typed `exit` into ends too.
#[gpui::test]
fn a_terminal_tells_when_its_program_ends(cx: &mut TestAppContext) {
    let cwd = scratch("exited");
    std::fs::create_dir_all(&cwd).unwrap();
    cx.update(cox::stage::terminal::bind_keys);
    let running = Running::start(Program::Shell, &cwd).unwrap();
    let (terminal, cx) = cx.add_window_view(|_, cx| Terminal::new(running, None, cx));
    cx.update(|window, cx| window.focus(&terminal.focus_handle(cx)));
    assert!(terminal.read_with(cx, |terminal, _| terminal.runs_a_shell()));
    let told = std::rc::Rc::new(std::cell::Cell::new(false));
    let _told = cx.update({
        let told = told.clone();
        |_, cx| {
            cx.subscribe(&terminal, move |_, _: &cox::stage::terminal::Exited, _| {
                told.set(true);
            })
        }
    });
    cx.run_until_parked();
    assert!(!told.get());

    cx.simulate_input("exit\n");
    wait_until(cx, |_| told.get());
    assert!(ended(cx, &terminal).is_some());
}
