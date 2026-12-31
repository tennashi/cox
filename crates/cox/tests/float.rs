//! A human talking to the standing thread in its float over the stage,
//! with the agents faked in memory.

#[expect(dead_code, reason = "these tests use only part of the fake agent")]
mod fake_agent;
#[expect(dead_code, reason = "these tests use only part of the fake daemon")]
mod fake_daemon;
use coxd::testing::scratch;
use coxd::testing::waits;

use std::sync::Arc;

use cox::chat::hand::hand;
use cox::chat::region::AddRegionToChat;
use cox::chat::view::ChatView;
use cox::float::ruler::{Chosen, Goes, Kind, Lane, Span};
use cox::float::{Kept as KeptFloat, Place};
use cox::ui::clock::clock;
use cox::workspace::Workspace;
use cox_core::entry::Attachment;
use cox_core::settings::{Choice, Setting};
use cox_core::storage;
use cox_core::store::{Ended, Habit, Store, TurnEnd, Unseen, Wrote};
use coxd::agent::mcp::{ChatRequest, Sees};
use coxd::chats::chat::bubbles::Row;
use coxd::chats::chat::conversation::{Entry, Report, Reports, Stands, State, Wake, WokenBy};
use coxd::daemon::wire::{HabitEdit, Pill};
use fake_agent::Event;
use fake_daemon::{
    Agents, Asks, FIRST_AGENT, FakeStages, Fakes, Kept, Made, OpenedOn, SECOND_AGENT,
    reads_to_the_end, settle, settle_until, settled, wheel,
};
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollWheelEvent,
    TestAppContext, TouchPhase, VisualTestContext, point, px,
};
use waits::given_up;

/// Opens the window on a chat of Cox's own, with a stand-in for its
/// stage, its input holding the keyboard.
fn open(cx: &mut TestAppContext) -> (Agents, Entity<Workspace>, &mut VisualTestContext) {
    let (agents, _asks, workspace, cx) = open_asking(cx);
    (agents, workspace, cx)
}

/// As [`open`], with where each chat's agent asks coxd, as Cox's tools
/// do, in the order the agents start.
fn open_asking(
    cx: &mut TestAppContext,
) -> (Agents, Asks, Entity<Workspace>, &mut VisualTestContext) {
    let fakes = Fakes::default();
    let agents = fakes.agents.clone();
    let asks = fakes.asks.clone();
    let stages = FakeStages {
        made: Some(Made::default()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home");
    let (workspace, cx) = fake_daemon::open_window(cx, home, Kept::Memory, fakes, stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    (agents, asks, workspace, cx)
}

/// The view of the chat shown.
fn shown(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Entity<ChatView> {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        let chat = workspace.shown().expect("a chat is shown");
        chat.view().expect("the chat shown has a view").clone()
    })
}

/// The view of the standing thread's conversation, in the float.
fn thread(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> Entity<ChatView> {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| {
        let view = workspace.float().view();
        view.expect("the float shows the thread").clone()
    })
}

/// Where what `selector` names is drawn, once the daemon has settled.
fn at(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    selector: &'static str,
) -> gpui::Bounds<Pixels> {
    settled(cx, workspace);
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

fn click(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, selector: &'static str) {
    let position = at(cx, workspace, selector).center();
    cx.simulate_click(position, Modifiers::none());
}

/// Drags the left button from `from` by `by`, in two moves.
fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, by: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(from + by * 0.5, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(from + by, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(from + by, MouseButton::Left, Modifiers::none());
}

/// Waits until a turn of the conversation `view` shows has ended.
async fn wait_for_turn(cx: &mut VisualTestContext, view: &Entity<ChatView>) {
    settle(cx).await;
    let (_waiting, timeout) = given_up();
    tokio::select! {
        () = cx.condition(view, |view, _| {
            matches!(view.conversation().state(), State::Idle | State::Closed)
                && !view.conversation().entries().is_empty()
        }) => {}
        _ = timeout => {
            let told = view.read_with(cx, |view, cx| {
                format!(
                    "{:?} {:?} input {:?}",
                    view.conversation().state(),
                    view.conversation().entries(),
                    view.input().read(cx).text()
                )
            });
            panic!("the agent never answered: {told}")
        }
    }
    settle(cx).await;
}

fn humans_lines(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> Vec<String> {
    view.read_with(cx, |view, _| {
        view.conversation()
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Human(line) => Some(line.clone()),
                _ => None,
            })
            .collect()
    })
}

/// How wide a character is in the tests, whose text is laid out as if
/// every character were as wide as the font is tall times 0.6.
const CHARACTER: f32 = 14. * 0.6;

/// Sends `line` to the conversation `view` shows, whose input has the
/// keyboard, and clicks its last reply, an echo of the line, at `column`
/// of its first line.
async fn say_and_click(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    view: &Entity<ChatView>,
    line: &str,
    column: f32,
) {
    cx.simulate_input(line);
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, view).await;
    settled(cx, workspace);
    let last = view.read_with(cx, |view, _| {
        let entries = view.conversation().entries();
        entries
            .iter()
            .rposition(|entry| matches!(entry, Entry::Reply(_)))
            .expect("the agent replied")
    });
    let reply = cx
        .debug_bounds(Box::leak(format!("reply-{last}").into_boxed_str()))
        .expect("the last reply is drawn");
    cx.simulate_click(
        point(
            reply.origin.x + px(CHARACTER * column),
            reply.origin.y + px(5.),
        ),
        Modifiers::none(),
    );
    settled(cx, workspace);
}

fn kept_float() -> KeptFloat {
    KeptFloat::read(&storage::path(storage::Kept::Float).expect("the test keeps its data"))
}

fn has_keyboard(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> bool {
    settled(cx, workspace);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.float().has_keyboard(window, cx)
    })
}

#[gpui::test]
async fn the_key_opens_the_float_on_the_standing_thread_and_hide_puts_it_away(
    cx: &mut TestAppContext,
) {
    let (agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);
    at(cx, &workspace, "float-pill");
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.float().is_open());
        assert_eq!(workspace.float().key(), None, "nothing made the thread yet");
    });

    cx.simulate_keystrokes("secondary-j");

    assert!(has_keyboard(cx, &workspace), "its composer takes the keys");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;
    assert_eq!(humans_lines(cx, &thread), ["hello Cox"]);
    assert_eq!(
        humans_lines(cx, &chat),
        [""; 0],
        "the chat shown heard none"
    );
    let prompted: Vec<bool> = agents
        .borrow()
        .iter()
        .map(|agent| agent.prompts().concat().contains("hello Cox"))
        .collect();
    assert_eq!(
        prompted,
        [false, true],
        "the line went to the thread's agent"
    );
    // It is in no list of chats.
    workspace.read_with(cx, |workspace, _| {
        let listed: Vec<u64> = workspace.listed().map(|(chat, _)| chat.key()).collect();
        let key = workspace.float().key().expect("the thread is listed apart");
        assert!(!listed.contains(&key));
        assert_eq!(listed.len(), 1);
        assert_eq!(workspace.float().pill(), Some(Pill::Sleeps { next: None }));
    });
    assert!(kept_float().open);

    click(cx, &workspace, "float-hide");

    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| assert!(!workspace.float().is_open()));
    assert!(!kept_float().open);
    let back = chat.read_with(cx, Focusable::focus_handle);
    cx.update(|window, _| assert!(back.is_focused(window), "the chat's input has the keys"));
    // The pill opens it again, on the same conversation.
    click(cx, &workspace, "float-pill");
    assert!(has_keyboard(cx, &workspace));
    assert_eq!(humans_lines(cx, &thread), ["hello Cox"]);
}

#[gpui::test]
async fn a_chat_the_thread_shows_is_shown_and_the_keyboard_stays_in_the_float(
    cx: &mut TestAppContext,
) {
    let (_agents, asks, workspace, cx) = open_asking(cx);
    let first = shown(cx, &workspace);
    let (key, number) = workspace.read_with(cx, |workspace, _| {
        let chat = workspace.shown().unwrap();
        (chat.key(), chat.kept().expect("the chat is kept").number())
    });
    cx.simulate_keystrokes("secondary-n");
    let other = shown(cx, &workspace);
    assert_ne!(other.read_with(cx, |view, _| view.key()), key);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("show me the first chat");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;
    assert!(has_keyboard(cx, &workspace));

    // The thread's agent, the last started, shows the first chat.
    let (answer, shown_now) = tokio::sync::oneshot::channel();
    asks.borrow()
        .last()
        .expect("the thread's agent asks")
        .send(ChatRequest::ShowChat {
            chat: number,
            answer,
        })
        .unwrap();
    settled(cx, &workspace);
    let answered = shown_now.await.unwrap();
    assert!(answered.is_ok(), "{answered:?}");
    settled(cx, &workspace);

    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.shown().map(cox::workspace::Chat::key), Some(key));
        assert!(workspace.float().is_open());
    });
    assert!(has_keyboard(cx, &workspace), "the float keeps the keys");
    cx.simulate_input("and then");
    let typed = |cx: &mut VisualTestContext, view: &Entity<ChatView>| {
        view.read_with(cx, |view, cx| view.input().read(cx).text().to_owned())
    };
    assert_eq!(typed(cx, &thread), "and then");
    assert_eq!(typed(cx, &first), "", "the chat shown took none of it");
}

#[gpui::test]
async fn the_thread_is_told_what_the_window_shows_and_its_agent_sees_it(cx: &mut TestAppContext) {
    let (agents, asks, workspace, cx) = open_asking(cx);
    shown(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("what is this");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    // The human's line tells the thread's agent, the last started, what
    // the window shows them.
    let told = agents.borrow().last().unwrap().prompts().concat();
    for line in [
        "- no project chosen: Cox's own chats, in no project",
        "- chat shown: \"",
        "- the float of their conversation with you is open",
    ] {
        assert!(told.contains(line), "{line}: {told}");
    }
    assert!(!told.contains("open over all of it"), "{told}");

    // Its agent asks to see the screen, as `see_screen` does.
    let see = |what| {
        let (answer, seen) = tokio::sync::oneshot::channel();
        asks.borrow()
            .last()
            .expect("the thread's agent asks")
            .send(ChatRequest::SeeScreen { what, answer })
            .unwrap();
        seen
    };
    // What opens over the window is told as it is then, and no more
    // once it closed.
    click(cx, &workspace, "open-settings");
    settled(cx, &workspace);
    assert!(workspace.read_with(cx, |workspace, _| workspace.settings().is_some()));
    let seen = see(Sees::Tab);
    settled(cx, &workspace);
    let sight = seen.await.unwrap().expect("a window is there");
    assert!(
        sight.text.contains("- open over all of it: the settings"),
        "{}",
        sight.text
    );
    cx.simulate_keystrokes("escape");
    settled(cx, &workspace);
    let seen = see(Sees::Tab);
    settled(cx, &workspace);
    let sight = seen.await.unwrap().expect("a window is there");
    assert!(
        !sight.text.contains("open over all of it"),
        "{}",
        sight.text
    );
    assert_eq!(sight.jpeg, None);
}

#[gpui::test]
fn the_key_brings_the_keyboard_to_an_open_float_before_it_hides_it(cx: &mut TestAppContext) {
    let (_agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    assert!(has_keyboard(cx, &workspace));
    let back = chat.read_with(cx, Focusable::focus_handle);
    cx.update(|window, _| window.focus(&back));
    assert!(!has_keyboard(cx, &workspace));

    cx.simulate_keystrokes("secondary-j");

    assert!(has_keyboard(cx, &workspace));
    workspace.read_with(cx, |workspace, _| assert!(workspace.float().is_open()));

    cx.simulate_keystrokes("secondary-j");

    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| assert!(!workspace.float().is_open()));
}

#[gpui::test]
fn the_float_stays_over_the_stage_as_it_is_moved_and_keeps_its_place(cx: &mut TestAppContext) {
    let (_agents, workspace, cx) = open(cx);
    cx.simulate_keystrokes("secondary-j");
    let (stage, panel) = (
        at(cx, &workspace, "stage-panel"),
        at(cx, &workspace, "chat-panel"),
    );
    let float = at(cx, &workspace, "float");
    assert!(stage.contains(&float.origin) && stage.contains(&float.bottom_right()));

    // Toward the chat's card, further than the stage is wide.
    let head = at(cx, &workspace, "float-head");
    drag(
        cx,
        head.origin + point(px(120.), px(20.)),
        point(px(2000.), px(-40.)),
    );

    let moved = at(cx, &workspace, "float");
    assert!(moved.left() > float.left(), "the head moved it");
    assert_eq!(moved.size, float.size);
    assert!(moved.right() < panel.left(), "never over the chat's card");
    assert!(stage.contains(&moved.origin) && stage.contains(&moved.bottom_right()));
    assert!(kept_float().place.at.is_some(), "where it was left is kept");
    // Put away and opened again, it is where it was left.
    click(cx, &workspace, "float-hide");
    click(cx, &workspace, "float-pill");
    assert_eq!(at(cx, &workspace, "float"), moved);

    let corner = at(cx, &workspace, "float-corner");
    drag(cx, corner.center(), point(px(-100.), px(-50.)));

    let resized = at(cx, &workspace, "float");
    assert_eq!(resized.origin, moved.origin);
    assert_eq!(resized.size.width, moved.size.width - px(100.));
    assert_eq!(resized.size.height, moved.size.height - px(50.));
    assert_eq!(
        kept_float().place.size,
        (
            f32::from(resized.size.width),
            f32::from(resized.size.height)
        )
    );
}

#[gpui::test]
fn the_float_opens_as_it_was_when_the_window_closed(cx: &mut TestAppContext) {
    scratch::data();
    let place = Place {
        at: Some((40., 60.)),
        size: (420., 320.),
    };
    let file = storage::path(storage::Kept::Float).unwrap();
    KeptFloat {
        open: true,
        place,
        folded: false,
    }
    .write(&file)
    .unwrap();

    let (_agents, workspace, cx) = open(cx);

    let chat = shown(cx, &workspace);
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.float().is_open());
        assert_eq!(workspace.float().place(), place);
        assert!(
            workspace.float().view().is_some(),
            "on the thread, made for it"
        );
    });
    let float = at(cx, &workspace, "float");
    assert_eq!(float.size, gpui::size(px(420.), px(320.)));
    // It takes the keyboard only when the human summons it.
    let input = chat.read_with(cx, Focusable::focus_handle);
    cx.update(|window, _| assert!(input.is_focused(window)));
}

#[gpui::test]
async fn the_float_stays_put_away_until_the_human_opens_it(cx: &mut TestAppContext) {
    let (agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);

    cx.simulate_input("hello");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &chat).await;

    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.float().is_open());
        assert_eq!(workspace.float().key(), None);
    });
    assert_eq!(agents.borrow().len(), 1, "no agent started for the thread");
    assert_eq!(kept_float(), KeptFloat::default());
}

fn pill(cx: &mut VisualTestContext) -> Option<Pill> {
    cx.update(|window, cx| {
        let workspace = window.root::<Workspace>().flatten().expect("a workspace");
        workspace.read(cx).float().pill()
    })
}

#[gpui::test]
async fn a_turn_that_ends_with_the_float_put_away_is_counted_on_the_pill_until_it_opens(
    cx: &mut TestAppContext,
) {
    let (agents, workspace, cx) = open(cx);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;
    assert_eq!(
        pill(cx),
        Some(Pill::Sleeps { next: None }),
        "the human saw it end"
    );

    // Put away before the answer comes: the agent holds its turn until
    // coxd has heard that the float is put away.
    cx.simulate_input("and again slowly");
    cx.simulate_keystrokes("enter");
    workspace.update_in(cx, Workspace::hide_float);
    settle_until(cx, |_| {
        agents
            .borrow()
            .iter()
            .any(|agent| agent.did(&fake_agent::Event::Held))
    })
    .await;
    settled(cx, &workspace);
    for agent in agents.borrow().iter() {
        agent.go_on();
    }

    let counted = Pill::Unseen(Unseen {
        found: 0,
        reported: 1,
    });
    settle_until(cx, |cx| pill(cx) == Some(counted)).await;
    at(cx, &workspace, "float-says");

    click(cx, &workspace, "float-pill");

    settle_until(cx, |cx| pill(cx) == Some(Pill::Sleeps { next: None })).await;
    assert_eq!(humans_lines(cx, &thread), ["hello Cox", "and again slowly"]);
    // Put away with nothing new, it counts nothing.
    click(cx, &workspace, "float-hide");
    settled(cx, &workspace);
    assert_eq!(pill(cx), Some(Pill::Sleeps { next: None }));
}

#[gpui::test]
async fn the_thread_asks_on_the_pill_and_the_float_takes_the_answer(cx: &mut TestAppContext) {
    let (_agents, workspace, cx) = open(cx);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("permission");
    cx.simulate_keystrokes("enter");
    workspace.update_in(cx, Workspace::hide_float);
    settle_until(cx, |cx| pill(cx) == Some(Pill::Asks)).await;
    at(cx, &workspace, "float-says");

    cx.simulate_keystrokes("secondary-j");

    assert!(has_keyboard(cx, &workspace), "the float takes the answer");
    // Put away and summoned while it asks, it has the keyboard still.
    cx.simulate_keystrokes("secondary-j");
    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| assert!(!workspace.float().is_open()));
    cx.simulate_keystrokes("secondary-j");
    assert!(
        has_keyboard(cx, &workspace),
        "the float takes the answer again"
    );
    cx.simulate_keystrokes("1");
    wait_for_turn(cx, &thread).await;
    assert_eq!(pill(cx), Some(Pill::Sleeps { next: None }));
    // The key puts it away again: it had the keyboard all along.
    cx.simulate_keystrokes("secondary-j");
    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| assert!(!workspace.float().is_open()));
}

#[gpui::test]
async fn the_wakes_the_thread_booked_show_under_the_head_and_the_human_takes_one_back(
    cx: &mut TestAppContext,
) {
    // The thread booked two wakes before the window opened.
    let path = scratch::made("store-booked").join("chats.sqlite");
    let store = cox_core::store::Store::open(&path).unwrap();
    store.make_standing("Cox").unwrap();
    let day = 24 * 60 * 60 * 1000;
    let now = jiff::Timestamp::now().as_millisecond();
    let review = store
        .book_wake(now + day, "Look at the review of #540.", now)
        .unwrap();
    let deploy = store
        .book_wake(now + 2 * day, "Look at the deploy.", now)
        .unwrap();
    let fakes = Fakes::default();
    let stages = FakeStages {
        made: Some(Made::default()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home");
    let (workspace, cx) = fake_daemon::open_window(cx, home, Kept::At(path), fakes, stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    let booked = |cx: &mut VisualTestContext| -> Vec<i64> {
        cx.update(|window, cx| {
            let workspace = window.root::<Workspace>().flatten().expect("a workspace");
            let wakes = workspace.read(cx).float().wakes().to_vec();
            wakes.iter().map(|wake| wake.id).collect()
        })
    };

    cx.simulate_keystrokes("secondary-j");

    settle_until(cx, |cx| booked(cx) == [review.id, deploy.id]).await;
    let first = at(cx, &workspace, "float-wake-1");
    let second = at(cx, &workspace, "float-wake-2");
    assert!(first.origin.y < second.origin.y, "the one due first first");
    // It sleeps until the first of them.
    assert_eq!(
        pill(cx),
        Some(Pill::Sleeps {
            next: Some(review.at)
        })
    );

    click(cx, &workspace, "float-unbook-1");

    settle_until(cx, |cx| booked(cx) == [deploy.id]).await;
    assert_eq!(store.booked_wakes().unwrap(), std::slice::from_ref(&deploy));
    assert_eq!(
        pill(cx),
        Some(Pill::Sleeps {
            next: Some(deploy.at)
        })
    );
    at(cx, &workspace, "float-wake-2");
}

/// The wake of the schedule `watch`, `ago` minutes before `now`.
fn watch_woke(now: i64, ago: i64) -> Entry {
    Entry::Wake(Wake {
        at: now - ago * 60 * 1000,
        by: WokenBy::Schedule {
            name: "watch".to_owned(),
        },
        line: "Look.".to_owned(),
    })
}

/// Opens the window on a standing thread that was woken before, as the
/// store at the path answered keeps it: ten hours ago and three hours
/// ago, when it found nothing; then, when it found CI failed; then on a
/// chat that ended; and that booked a wake in an hour, and one in two
/// days. Its float is open.
fn open_woken(
    cx: &mut TestAppContext,
) -> (
    cox_core::store::Store,
    [i64; 2],
    Entity<Workspace>,
    &mut VisualTestContext,
) {
    open_woken_with(cx, |_, _| {})
}

/// As [`open_woken`], on a store `seed` writes to first, given the time
/// the wakes are counted back from.
fn open_woken_with(
    cx: &mut TestAppContext,
    seed: impl FnOnce(&cox_core::store::Store, i64),
) -> (
    cox_core::store::Store,
    [i64; 2],
    Entity<Workspace>,
    &mut VisualTestContext,
) {
    let path = scratch::made("store-woken").join("chats.sqlite");
    let store = cox_core::store::Store::open(&path).unwrap();
    let thread = store.make_standing("Cox").unwrap().id;
    let now = jiff::Timestamp::now().as_millisecond();
    seed(&store, now);
    let said = [
        watch_woke(now, 600),
        Entry::Reply("Checked 2 pull requests.\nNOTHING TO TELL".to_owned()),
        watch_woke(now, 180),
        Entry::Reply("NOTHING TO TELL".to_owned()),
        watch_woke(now, 120),
        Entry::Reply("CI failed on #540.\nIts log says the cart test.".to_owned()),
        Entry::Wake(Wake {
            at: now - 60 * 60 * 1000,
            by: WokenBy::Chats {
                chats: 2,
                ended: 2,
                named: vec!["Cart total (shop)".to_owned(), "Notes".to_owned()],
            },
            line: "Look over the chats.".to_owned(),
        }),
        Entry::Reply("Both ended.".to_owned()),
    ];
    for (number, entry) in said.iter().enumerate() {
        store.keep_entry(thread, number, entry).unwrap();
    }
    let hour = 60 * 60 * 1000;
    let review = store.book_wake(now + hour, "Look at the review.", now);
    let deploy = store.book_wake(now + 48 * hour, "Look at the deploy.", now);
    let booked = [review.unwrap().id, deploy.unwrap().id];
    let fakes = Fakes::default();
    let stages = FakeStages {
        made: Some(Made::default()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home");
    let (workspace, cx) = fake_daemon::open_window(cx, home, Kept::At(path), fakes, stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    settled(cx, &workspace);
    (store, booked, workspace, cx)
}

/// The marks the float's ruler draws, each by its lane, what its wake
/// came to and where a click on it goes.
fn marks(cx: &mut VisualTestContext) -> Vec<(Lane, Kind, Goes)> {
    cx.update(|window, cx| {
        let workspace = window.root::<Workspace>().flatten().expect("a workspace");
        let marks = workspace.read(cx).float().marks();
        marks
            .iter()
            .map(|mark| (mark.lane, mark.kind, mark.goes))
            .collect()
    })
}

#[gpui::test]
async fn the_ruler_marks_the_wakes_of_a_day_by_what_woke_the_thread_and_what_each_came_to(
    cx: &mut TestAppContext,
) {
    let (_store, [review, _deploy], workspace, cx) = open_woken(cx);

    let day = [
        (Lane::Schedule, Kind::Quiet, Goes::Quiet(0)),
        (Lane::Schedule, Kind::Quiet, Goes::Quiet(2)),
        (Lane::Schedule, Kind::Found, Goes::Turn(4)),
        (Lane::Chats, Kind::Found, Goes::Turn(6)),
        (Lane::Booked, Kind::Due, Goes::Booked(review)),
    ];
    settle_until(cx, |cx| marks(cx) == day).await;
    // Under the head, over the wakes booked, which stay.
    let (head, ruler) = (
        at(cx, &workspace, "float-head"),
        at(cx, &workspace, "pulse"),
    );
    let booked = at(cx, &workspace, "float-wake-1");
    assert!(head.bottom() <= ruler.top() && ruler.bottom() <= booked.top());
    at(cx, &workspace, "float-wake-2");
    // The wake booked for the day after next is counted past its lane's
    // end.
    let beyond = at(cx, &workspace, "pulse-beyond");
    assert!(ruler.contains(&beyond.center()));
    // Each mark where its time is: the quiet ones before the one that
    // found something, all before now, the wake booked after it.
    let quiet = at(cx, &workspace, "pulse-mark-2");
    let found = at(cx, &workspace, "pulse-mark-4");
    let chats = at(cx, &workspace, "pulse-mark-6");
    let due = at(cx, &workspace, "pulse-booked-1");
    let now = at(cx, &workspace, "pulse-now-line").center().x;
    assert!(quiet.center().x < found.center().x && found.center().x < chats.center().x);
    assert!(chats.center().x < now && now < due.center().x);
    assert!(
        found.top() < due.top() && due.top() < chats.top(),
        "a lane each"
    );
    workspace.read_with(cx, |workspace, _| {
        let float = workspace.float();
        let now = jiff::Zoned::now();
        let marks = float.marks();
        let said = cox::float::ruler::says(&marks[2], &now);
        assert_eq!(
            (said.source, said.name.as_str(), said.came, said.line),
            (
                "Schedule",
                "watch",
                "Found",
                Some("CI failed on #540.".to_owned())
            )
        );
        let said = cox::float::ruler::says(&marks[3], &now);
        assert_eq!(
            (said.source, said.name.as_str(), said.line),
            (
                "Chats",
                "2 chats",
                Some("Cart total (shop) · 1 more".to_owned())
            )
        );
        let (counts, _) = float.ruler().counts(&marks, &now);
        assert_eq!(counts, "4 wakes · 2 found");
    });

    // Six hours leave out the wake of ten hours ago.
    click(cx, &workspace, "pulse-span-6h");
    settle_until(cx, |cx| marks(cx) == day[1..]).await;
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.float().ruler().span(), Span::Six);
    });
    // A step earlier leaves out the last hour and a half and what is
    // to come, and `Now` comes back.
    click(cx, &workspace, "pulse-earlier");
    settle_until(cx, |cx| marks(cx) == day[1..3]).await;
    click(cx, &workspace, "pulse-now");
    settle_until(cx, |cx| marks(cx) == day[1..]).await;
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.float().ruler().is_moved());
    });
    click(cx, &workspace, "pulse-later");
    click(cx, &workspace, "pulse-span-24h");
    settle_until(cx, |cx| marks(cx) == day).await;
}

#[gpui::test]
async fn the_counts_fold_the_ruler_to_its_top_line_and_it_stays_folded_until_they_open_it(
    cx: &mut TestAppContext,
) {
    let (_chats, now, workspace, cx) = open_worked(cx);
    let started = now - 180 * MINUTE;
    settle_until(cx, |cx| marks(cx).len() == 5).await;
    let first = named(format!("pulse-busy-{started}"));
    settle_until(cx, |cx| cx.debug_bounds(first).is_some()).await;
    click(cx, &workspace, first);
    at(cx, &workspace, "pulse-detail");
    let open = at(cx, &workspace, "pulse");
    let talked = at(cx, &workspace, "float-talk");

    click(cx, &workspace, "pulse-fold");
    let folded = at(cx, &workspace, "pulse");
    assert_eq!(folded.size.height, px(6. + 22. + 4. + 1.));
    assert_eq!(folded.top(), open.top());
    assert!(folded.contains(&at(cx, &workspace, "pulse-counts").center()));
    // The conversation has what the lanes and the list left.
    let roomier = at(cx, &workspace, "float-talk");
    assert_eq!(roomier.bottom(), talked.bottom());
    assert_eq!(
        talked.top() - roomier.top(),
        open.size.height - folded.size.height
    );
    workspace.read_with(cx, |workspace, _| {
        let float = workspace.float();
        assert!(float.ruler_folded());
        assert_eq!(float.ruler().chosen(), None);
        assert_eq!(float.mark_at(&float.marks()[0]), None);
    });
    assert!(kept_float().folded);
    assert!(state(cx, &workspace).contains(", folded: "));

    // Put away and summoned again, it is folded still.
    click(cx, &workspace, "float-hide");
    cx.simulate_keystrokes("secondary-j");
    assert_eq!(at(cx, &workspace, "pulse").size.height, folded.size.height);

    click(cx, &workspace, "pulse-fold");
    assert_eq!(at(cx, &workspace, "pulse").size.height, px(RULER));
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.float().ruler().chosen(),
            None,
            "nothing is chosen on a ruler opened again"
        );
    });
    assert!(!kept_float().folded);
    assert!(!state(cx, &workspace).contains(", folded: "));
}

#[gpui::test]
fn the_ruler_opens_folded_as_it_was_when_the_window_closed(cx: &mut TestAppContext) {
    scratch::data();
    let file = storage::path(storage::Kept::Float).unwrap();
    KeptFloat {
        open: true,
        place: Place::default(),
        folded: true,
    }
    .write(&file)
    .unwrap();

    let (_agents, workspace, cx) = open(cx);

    shown(cx, &workspace);
    assert_eq!(
        at(cx, &workspace, "pulse").size.height,
        px(6. + 22. + 4. + 1.)
    );
    at(cx, &workspace, "pulse-fold");
    assert_eq!(drawn(cx, &workspace, "pulse-now-line".to_owned()), None);
}

const MINUTE: i64 = 60 * 1000;

/// How tall the ruler is while it lists nothing: its top line, three
/// lanes of 14 and the hours under them.
const RULER: f32 = 6. + 22. + 3. + (3. * 14. + 16.) + 4. + 1.;

/// Opens the window as [`open_woken`] does, on a store in which chats
/// worked, counted back from the time answered last: the first answered
/// from three hours ago until half an hour ago, through the wake on the
/// chats of an hour ago; the second with it for its first ten minutes;
/// and a third for 90 seconds, from twenty minutes ago.
fn open_worked(
    cx: &mut TestAppContext,
) -> (
    [cox_core::store::ChatId; 2],
    i64,
    Entity<Workspace>,
    &mut VisualTestContext,
) {
    let kept = std::rc::Rc::new(std::cell::Cell::new(None));
    let seeded = kept.clone();
    let (_store, _booked, workspace, cx) = open_woken_with(cx, move |store, now| {
        let shop = store.project(&scratch::made("shop-worked"), "shop");
        let shop = Some(shop.unwrap());
        let worked = |name: &str, from: i64, until: i64| {
            let chat = store.add_chat(shop, name).unwrap();
            let asked = Entry::Human(format!("{name}."));
            store.keep_entry_at(chat, 0, &asked, from).unwrap();
            let end = TurnEnd {
                at: until,
                how: Ended::Done,
                why: None,
            };
            store.keep_turn_end(chat, &end).unwrap();
            chat
        };
        let cart = worked("Fix the cart", now - 180 * MINUTE, now - 30 * MINUTE);
        let tests = worked("Run the tests", now - 180 * MINUTE, now - 170 * MINUTE);
        worked(
            "Bump serde",
            now - 20 * MINUTE,
            now - 20 * MINUTE + 90 * 1000,
        );
        seeded.set(Some((cart, tests, now)));
    });
    let (cart, tests, now) = kept.get().expect("the store was seeded");
    ([cart, tests], now, workspace, cx)
}

/// The parts of the band of the stretch that started at `started`, as
/// the float's ruler draws them now.
fn parts(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    started: i64,
) -> Vec<cox::float::ruler::Part> {
    workspace.read_with(cx, |workspace, _| {
        let bands = workspace.float().bands();
        let band = bands.iter().find(|band| band.busy.from == started);
        band.expect("the band of the long stretch").parts.clone()
    })
}

/// What names `name` among what is drawn, for as long as the test runs.
fn named(name: String) -> &'static str {
    name.leak()
}

#[gpui::test]
async fn the_lane_of_the_chats_draws_when_chats_worked_as_bands_of_parts_held_by_their_ends(
    cx: &mut TestAppContext,
) {
    let (_chats, now, workspace, cx) = open_worked(cx);
    let started = now - 180 * MINUTE;
    settle_until(cx, |cx| marks(cx).len() == 5).await;
    let band = named(format!("pulse-band-{started}"));
    let short = named(format!("pulse-band-{}", now - 20 * MINUTE));
    settle_until(cx, |cx| cx.debug_bounds(band).is_some()).await;

    let ruler = at(cx, &workspace, "pulse");
    let drawn_band = at(cx, &workspace, band);
    let woke = at(cx, &workspace, "pulse-mark-6");
    let found = at(cx, &workspace, "pulse-mark-4");
    let field = ruler.size.width - px(2. * 12. + 62.);
    let along =
        |minutes_ago: f32| ruler.left() + px(12. + 62.) + field * (0.75 - minutes_ago / 1440.);
    assert_eq!(
        (drawn_band.top(), drawn_band.size.height),
        (woke.top(), px(14.))
    );
    assert!((drawn_band.left() - along(180.)).abs() < px(1.));
    assert!((drawn_band.right() - along(30.)).abs() < px(1.));
    assert!(drawn_band.left() < woke.left() && woke.right() < drawn_band.right());
    assert!(woke.size.width < px(8.));
    assert!(found.size.width > woke.size.width);
    let drawn_short = at(cx, &workspace, short);
    assert_eq!(drawn_short.size.width, px(4.));
    assert!((drawn_short.right() - along(18.5)).abs() < px(1.));
    assert_eq!(ruler.size.height, px(RULER));
    assert_eq!(drawn(cx, &workspace, "pulse-detail".to_owned()), None);

    let parts = parts(cx, &workspace, started);
    assert!(parts.len() >= 3, "150 minutes hold two whole hours' starts");
    let mut left = drawn_band.left();
    for part in &parts {
        assert!(part.until - part.from <= 60 * MINUTE);
        let drawn_part = at(cx, &workspace, named(format!("pulse-busy-{}", part.from)));
        assert!((drawn_part.left() - left).abs() < px(0.5));
        left = drawn_part.right();
    }
    assert!((left - drawn_band.right()).abs() < px(0.5));
    assert_eq!(parts[0].from, started);
}

#[gpui::test]
async fn a_click_on_a_part_of_a_band_lists_the_chats_and_the_wakes_of_its_time(
    cx: &mut TestAppContext,
) {
    let ([cart, tests], now, workspace, cx) = open_worked(cx);
    let (started, woken) = (now - 180 * MINUTE, now - 60 * MINUTE);
    settle_until(cx, |cx| marks(cx).len() == 5).await;
    let first = named(format!("pulse-busy-{started}"));
    let row = named(format!("pulse-busy-chat-{}", cart.number()));
    let show = named(format!("pulse-detail-show-{woken}"));
    settle_until(cx, |cx| cx.debug_bounds(first).is_some()).await;
    let tall = px(RULER);
    let parts = parts(cx, &workspace, started);

    let part = parts
        .iter()
        .find(|part| part.from <= woken && woken < part.until);
    let part = part.expect("the wake went while the chat worked");
    let drawn_part = at(cx, &workspace, named(format!("pulse-busy-{}", part.from)));
    let beside = if woken - part.from >= 15 * MINUTE {
        drawn_part.left() + px(2.)
    } else {
        drawn_part.right() - px(2.)
    };
    cx.simulate_click(
        gpui::point(beside, drawn_part.center().y),
        Modifiers::none(),
    );
    let detail = at(cx, &workspace, "pulse-detail");
    let ruler = at(cx, &workspace, "pulse");
    assert!(ruler.size.height > tall && ruler.contains(&detail.center()));
    assert!(detail.contains(&at(cx, &workspace, row).center()));
    let other = format!("pulse-busy-chat-{}", tests.number());
    assert_eq!(drawn(cx, &workspace, other.clone()), None);
    let chosen = Chosen::Band {
        stretch: started,
        part: part.from,
    };
    let says = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            let float = workspace.float();
            let chosen = float.ruler().chosen();
            let bands = float.bands();
            let part = bands
                .iter()
                .find_map(|band| Some((band, band.chosen(chosen)?)));
            let (band, part) = part.expect("a part is chosen");
            (chosen, band.says(part, &jiff::Zoned::now()))
        })
    };
    let (now_chosen, said) = says(cx);
    assert_eq!(now_chosen, Some(chosen));
    assert_eq!(said.count, "1 chat");
    let chat = &said.chats[0];
    assert_eq!(
        (chat.chat, chat.project.as_deref(), chat.title.as_str()),
        (cart, Some("shop"), "Fix the cart")
    );
    let thread = thread(cx, &workspace);
    click(cx, &workspace, show);
    settled(cx, &workspace);
    thread.read_with(cx, |view, _| assert_eq!(view.marked(), Some(6)));
    at(cx, &workspace, "pulse-detail");

    workspace.read_with(cx, |workspace, _| {
        let shown = workspace.shown().and_then(cox::workspace::Chat::kept);
        assert_ne!(shown, Some(cart));
    });
    click(cx, &workspace, row);
    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| {
        let shown = workspace.shown().and_then(cox::workspace::Chat::kept);
        assert_eq!(shown, Some(cart));
        assert!(workspace.float().is_open(), "the float stays as it was");
    });

    let listed = |cx: &mut VisualTestContext| at(cx, &workspace, "pulse").size.height > tall;
    click(cx, &workspace, "pulse-mark-6");
    assert!(!listed(cx));
    workspace.read_with(cx, |workspace, _| {
        let chosen = workspace.float().ruler().chosen();
        assert_eq!(chosen, Some(Chosen::Mark(Lane::Chats, woken)));
    });
    click(cx, &workspace, first);
    assert!(listed(cx));
    assert_eq!(says(cx).1.count, "2 chats");
    assert!(drawn(cx, &workspace, other).is_some());
    click(cx, &workspace, first);
    assert!(!listed(cx));
    click(cx, &workspace, first);
    assert!(listed(cx));
    click(cx, &workspace, "pulse-detail-hide");
    assert_eq!(at(cx, &workspace, "pulse").size.height, tall);
}

#[gpui::test]
async fn a_click_on_a_mark_goes_to_its_turn_opens_its_quiet_run_or_lights_its_booked_row(
    cx: &mut TestAppContext,
) {
    let (store, [review, deploy], workspace, cx) = open_woken(cx);
    settle_until(cx, |cx| marks(cx).len() == 5).await;
    let thread = thread(cx, &workspace);
    let quiet = |cx: &mut VisualTestContext| thread.read_with(cx, |view, _| view.quiet_shown());
    // The wakes that found nothing are on the ruler alone.
    assert_eq!(quiet(cx), []);

    // One that found something: its turn, marked a moment.
    click(cx, &workspace, "pulse-mark-4");
    settled(cx, &workspace);
    thread.read_with(cx, |view, _| assert_eq!(view.marked(), Some(4)));
    assert_eq!(quiet(cx), []);

    // One that found nothing: its run opens where it was, with all of
    // its wakes, until the human hides it.
    click(cx, &workspace, "pulse-mark-2");
    settled(cx, &workspace);
    assert_eq!(quiet(cx), [(0..4, true)]);
    thread.read_with(cx, |view, _| assert_eq!(view.marked(), Some(0)));
    click(cx, &workspace, "quiet-0");
    settled(cx, &workspace);
    assert_eq!(quiet(cx), []);

    // A wake booked that is due: its row, where `Remove` is.
    let lit = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let workspace = window.root::<Workspace>().flatten().expect("a workspace");
            workspace.read(cx).float().ruler().lit()
        })
    };
    assert_eq!(lit(cx), None);
    click(cx, &workspace, "pulse-booked-1");
    settled(cx, &workspace);
    assert_eq!(lit(cx), Some(review));
    click(cx, &workspace, "float-unbook-1");
    settle_until(cx, |cx| marks(cx).len() == 4).await;
    assert_eq!(store.booked_wakes().unwrap().len(), 1);
    assert_eq!(store.booked_wakes().unwrap()[0].id, deploy);
    // Another mark chosen, no row is lit.
    click(cx, &workspace, "pulse-mark-6");
    settled(cx, &workspace);
    assert_eq!(lit(cx), None);
    thread.read_with(cx, |view, _| assert_eq!(view.marked(), Some(6)));
}

#[gpui::test]
async fn a_link_to_a_chat_clicked_in_the_float_shows_that_chat(cx: &mut TestAppContext) {
    let (_agents, workspace, cx) = open(cx);
    let (first, kept) = workspace.read_with(cx, |workspace, _| {
        let chat = workspace.shown().expect("a chat is shown");
        (chat.key(), chat.kept().expect("the chat is kept"))
    });
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| {
        assert_ne!(
            workspace.shown().map(cox::workspace::Chat::key),
            Some(first)
        );
    });
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    // The thread's first line is told what the thread is, which the
    // agent echoes: the next reply holds the line alone.
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    // The reply reads "echo: see first", the chat's name a link.
    let line = format!("see [first]({})", kept.link());
    say_and_click(cx, &workspace, &thread, &line, 11.5).await;

    workspace.read_with(cx, |workspace, _| {
        assert_eq!(
            workspace.shown().map(cox::workspace::Chat::key),
            Some(first)
        );
        assert!(workspace.float().is_open(), "the float stays as it was");
    });
}

#[gpui::test]
async fn a_link_to_the_standing_thread_clicked_in_a_chat_opens_the_float(cx: &mut TestAppContext) {
    let (_agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);
    // Opening the float makes the thread, which coxd then lists.
    cx.simulate_keystrokes("secondary-j");
    settled(cx, &workspace);
    let kept = workspace.read_with(cx, |workspace, _| {
        workspace.float().kept().expect("the thread is listed")
    });
    click(cx, &workspace, "float-hide");
    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| assert!(!workspace.float().is_open()));
    let input = chat.read_with(cx, Focusable::focus_handle);
    cx.update(|window, _| window.focus(&input));

    let line = format!("see [thread]({})", kept.link());
    say_and_click(cx, &workspace, &chat, &line, 11.5).await;

    let key = chat.read_with(cx, |chat, _| chat.key());
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.float().is_open());
        assert_eq!(workspace.shown().map(cox::workspace::Chat::key), Some(key));
    });
}

#[gpui::test]
async fn a_link_to_a_chat_the_window_has_not_does_nothing(cx: &mut TestAppContext) {
    let (_agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);

    say_and_click(cx, &workspace, &chat, "see [gone](cox://kept/4096)", 11.5).await;

    let key = chat.read_with(cx, |chat, _| chat.key());
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.shown().map(cox::workspace::Chat::key), Some(key));
        assert!(!workspace.float().is_open());
    });
}

#[gpui::test]
async fn a_link_clicked_in_the_float_opens_on_the_stage_of_its_project(cx: &mut TestAppContext) {
    let opened = OpenedOn::default();
    let stages = FakeStages {
        opened_on: Some(opened.clone()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home-links");
    let (workspace, cx) =
        fake_daemon::open_window(cx, home, Kept::Memory, Fakes::default(), stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    let shop = scratch::made("shop-links");
    std::fs::write(shop.join("README.md"), "# Shop\n").unwrap();
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open(Some(shop.clone()), window, cx);
    });
    settled(cx, &workspace);
    let (cox, shop) = workspace.read_with(cx, |workspace, _| {
        let projects = workspace.projects();
        (projects[0].folder().to_owned(), workspace.chosen())
    });
    assert_ne!(shop, 0, "the shop's chat is shown");
    let shop_folder = workspace.read_with(cx, |workspace, _| {
        workspace.projects()[shop].folder().to_owned()
    });

    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    // Of no project: on the stage of Cox's own, at the top of the rail.
    let slack = "https://acme.slack.com/archives/C1/p1700000000";
    say_and_click(
        cx,
        &workspace,
        &thread,
        &format!("see [here]({slack})"),
        11.5,
    )
    .await;
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.chosen(), 0);
        assert!(workspace.float().is_open(), "the float stays open");
    });
    assert!(has_keyboard(cx, &workspace), "the float keeps the keyboard");
    assert_eq!(opened.borrow().last(), Some(&(cox, slack.to_owned())));

    // A file of the shop: on the shop's stage.
    let readme = shop_folder.join("README.md").display().to_string();
    say_and_click(
        cx,
        &workspace,
        &thread,
        &format!("see [here]({readme})"),
        11.5,
    )
    .await;
    workspace.read_with(cx, |workspace, _| assert_eq!(workspace.chosen(), shop));
    assert_eq!(opened.borrow().last(), Some(&(shop_folder, readme)));
}

/// Where what `selector` names is drawn, if it is.
fn drawn(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    selector: String,
) -> Option<gpui::Bounds<Pixels>> {
    settled(cx, workspace);
    cx.debug_bounds(selector.leak())
}

/// The rows the conversation `view` shows reads as.
fn rows(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> Vec<Row> {
    view.read_with(cx, |view, _| view.rows())
}

/// The entries whose details the conversation `view` shows has open.
fn details(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    view: &Entity<ChatView>,
) -> Option<std::ops::Range<usize>> {
    settled(cx, workspace);
    view.read_with(cx, |view, _| view.details())
}

/// Whether a turn of the conversation `view` shows runs.
fn runs(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> bool {
    view.read_with(cx, |view, _| {
        !matches!(view.conversation().state(), State::Idle | State::Closed)
    })
}

/// Opens the window with its float open on the standing thread, which
/// took a first turn: the human's line, a step, as what Cox tells the
/// agent with the thread's first line has the fake agent take one, and
/// its reply, the entries before [`BEFORE`].
async fn open_thread(
    cx: &mut TestAppContext,
) -> (
    Agents,
    Entity<Workspace>,
    Entity<ChatView>,
    &mut VisualTestContext,
) {
    let (agents, workspace, cx) = open(cx);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;
    let entries = thread.read_with(cx, |view, _| view.conversation().entries().len());
    assert_eq!(entries, BEFORE);
    (agents, workspace, thread, cx)
}

/// How many entries the thread [`open_thread`] opens holds.
const BEFORE: usize = 3;

/// The rows the thread [`open_thread`] opens reads as.
fn rows_before() -> Vec<Row> {
    let greeted = Row::Cox {
        work: 1..2,
        shows: Some(2),
        live: false,
    };
    vec![Row::Said { at: 0..1 }, greeted]
}

/// When each entry of the conversation `view` shows was said, as the
/// float says a time, by its place: empty of one no time is known of.
fn said_at(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> Vec<String> {
    let now = jiff::Zoned::now();
    view.read_with(cx, |view, _| {
        let times = view.conversation().times().iter();
        times
            .map(|at| at.and_then(|at| clock(at, &now)).unwrap_or_default())
            .collect()
    })
}

#[gpui::test]
async fn a_message_says_when_it_was_said_and_one_no_time_is_known_of_says_none(
    cx: &mut TestAppContext,
) {
    let before = cox_core::store::now();
    let (_agents, workspace, thread, cx) = open_thread(cx).await;

    // The daemon told when the human's line and Cox's reply were said.
    let times = thread.read_with(cx, |view, _| view.conversation().times().to_vec());
    assert!(
        times.iter().all(|at| at.is_some_and(|at| at >= before)),
        "{times:?}"
    );
    let float = at(cx, &workspace, "float");
    let said = at(cx, &workspace, "said-0");
    let read = at(cx, &workspace, "read-0");
    let humans = at(cx, &workspace, "time-0");
    assert!(
        said.bottom() <= humans.top() && read.contains(&humans.origin),
        "{humans:?} with {read:?} under {said:?}"
    );
    let bubble = at(cx, &workspace, "bubble-2");
    let coxs = at(cx, &workspace, "time-2");
    assert!(bubble.bottom() <= coxs.top(), "{coxs:?} under {bubble:?}");
    assert!(
        coxs.left() - float.left() < px(24.),
        "at the left, as Cox's"
    );
    // The work behind the reply says no time of its own.
    assert_eq!(cx.debug_bounds("time-1"), None);

    // An entry a daemon that tells no times sent shows none, and its
    // line keeps what else it says.
    hears(cx, &thread, Entry::Human("and again".to_owned()));
    hears(cx, &thread, Entry::Reply("Again.".to_owned()));
    at(cx, &workspace, "said-3");
    at(cx, &workspace, "read-3");
    at(cx, &workspace, "bubble-4");
    assert_eq!(cx.debug_bounds("time-3"), None);
    assert_eq!(cx.debug_bounds("time-4"), None);
    assert_eq!(at(cx, &workspace, "time-0"), humans, "the rest stay");

    let told =
        cx.update(|window, cx| cox::inspect::describe(workspace.read(cx), None, None, window, cx));
    let said = said_at(cx, &thread);
    let rows = format!(
        "  Shown as bubbles, 4 rows:\n    entry 1: the human's, said {}\n    \
        entries 2–3: Cox's, under \"1 step\", said {}\n    entry 4: the human's\n    \
        entry 5: Cox's\n",
        said[0], said[2]
    );
    assert!(told.contains(&rows), "{told}");
}

#[gpui::test]
async fn the_work_behind_a_reply_is_one_row_and_opens_inside_the_float(cx: &mut TestAppContext) {
    let (_agents, workspace, thread, cx) = open_thread(cx).await;
    cx.simulate_input("think tool twice");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    // The human's line, then a thought, a step and the reply they led
    // to: the agent's other step is the one of its first turn, by its
    // id, taken again.
    let behind = Row::Cox {
        work: 4..6,
        shows: Some(6),
        live: false,
    };
    let read = rows(cx, &thread);
    assert_eq!(read[..2], rows_before());
    assert_eq!(read[2..], [Row::Said { at: 3..4 }, behind.clone()]);
    thread.read_with(cx, |view, _| {
        let words = behind.summary(view.conversation().entries());
        assert_eq!(words.as_deref(), Some("1 step · 1 thought"));
    });
    let float = at(cx, &workspace, "float");
    let said = at(cx, &workspace, "said-3");
    let bubble = at(cx, &workspace, "bubble-6");
    let summary = at(cx, &workspace, "summary-4");
    assert!(
        float.right() - said.right() < px(24.),
        "the human's at the right"
    );
    assert!(bubble.left() - float.left() < px(24.), "Cox's at the left");
    assert!(
        said.bottom() <= summary.top() && summary.bottom() <= bubble.top(),
        "{said:?} over {summary:?} over {bubble:?}"
    );
    for index in 4..6 {
        for work in ["step", "work", "gathered", "content"] {
            let drawn = drawn(cx, &workspace, format!("{work}-{index}"));
            assert_eq!(drawn, None, "{work}-{index} is drawn among the messages");
        }
    }
    assert_eq!(details(cx, &workspace, &thread), None);
    assert_eq!(cx.debug_bounds("details"), None);

    click(cx, &workspace, "summary-4");

    assert_eq!(details(cx, &workspace, &thread), Some(4..6));
    let sheet = at(cx, &workspace, "details");
    assert!(
        float.contains(&sheet.origin) && float.contains(&sheet.bottom_right()),
        "the sheet lies inside the float: {sheet:?} in {float:?}"
    );
    for detail in ["detail-4", "detail-5"] {
        let detail = at(cx, &workspace, detail);
        assert!(sheet.contains(&detail.origin));
    }
    // The float and the conversation under the sheet are where they were.
    assert_eq!(at(cx, &workspace, "float"), float);
    assert_eq!(at(cx, &workspace, "bubble-6"), bubble);
    assert!(
        has_keyboard(cx, &workspace),
        "the keyboard stays in the float"
    );
    assert!(!types_in(cx, &thread), "the sheet has the keys");

    // The state tells the rows, and that the details of one are open.
    let told =
        cx.update(|window, cx| cox::inspect::describe(workspace.read(cx), None, None, window, cx));
    let said = said_at(cx, &thread);
    let rows = format!(
        "  Shown as bubbles, 4 rows:\n    entry 1: the human's, said {}\n    \
        entries 2–3: Cox's, under \"1 step\", said {}\n    entry 4: the human's, said {}\n    \
        entries 5–7: Cox's, under \"1 step · 1 thought\", its details open, said {}\n",
        said[0], said[2], said[3], said[6]
    );
    assert!(told.contains(&rows), "{told}");

    // A click on the text of the reply opens them as well.
    cx.simulate_keystrokes("escape");
    assert_eq!(details(cx, &workspace, &thread), None);
    let reply = at(cx, &workspace, "reply-6");
    cx.simulate_click(
        point(
            reply.origin.x + px(CHARACTER * 1.5),
            reply.origin.y + px(5.),
        ),
        Modifiers::none(),
    );
    assert_eq!(details(cx, &workspace, &thread), Some(4..6));
}

#[gpui::test]
async fn escape_the_shade_and_the_close_control_put_the_details_away_and_stop_nothing(
    cx: &mut TestAppContext,
) {
    type Closes = fn(&mut VisualTestContext, &Entity<Workspace>);
    let (agents, workspace, thread, cx) = open_thread(cx).await;
    cx.simulate_input("think wait");
    cx.simulate_keystrokes("enter");
    settle_until(cx, |cx| {
        thread.read_with(cx, |view, _| {
            let entries = view.conversation().entries();
            matches!(entries.last(), Some(Entry::Reply(reply)) if reply == "waiting")
        })
    })
    .await;
    assert!(runs(cx, &thread));

    let ways: [(&str, Closes); 3] = [
        ("Escape", |cx, _| cx.simulate_keystrokes("escape")),
        ("the close control", |cx, workspace| {
            click(cx, workspace, "details-close");
        }),
        ("the shade", |cx, workspace| {
            // Over the sheet, which leaves the top of the conversation
            // in sight.
            let shade = at(cx, workspace, "details-shade");
            let beside = shade.origin + point(px(20.), px(10.));
            cx.simulate_click(beside, Modifiers::none());
        }),
    ];
    for (way, close) in ways {
        click(cx, &workspace, "summary-4");
        assert_eq!(details(cx, &workspace, &thread), Some(4..5));
        assert!(!types_in(cx, &thread));

        close(cx, &workspace);

        assert_eq!(details(cx, &workspace, &thread), None, "{way} closes");
        assert!(runs(cx, &thread), "{way} stops no turn");
        assert!(types_in(cx, &thread), "{way} gives the input the keys");
    }
    assert_eq!(agents.borrow()[1].cancels(), 0);

    // With no details open, Escape stops the turn, as it did.
    cx.simulate_keystrokes("escape");
    wait_for_turn(cx, &thread).await;
    assert_eq!(agents.borrow()[1].cancels(), 1);
}

/// Adds `entry` to the conversation `view` shows, as the daemon tells of
/// one more.
fn hears(cx: &mut VisualTestContext, view: &Entity<ChatView>, entry: Entry) {
    view.update(cx, |view, cx| {
        let mut patch = view.conversation().patch(&[]);
        patch.entries.push((patch.len, entry));
        patch.len += 1;
        view.apply(patch, cx);
    });
}

#[gpui::test]
async fn what_chats_reported_is_among_the_work_and_reads_in_the_details(cx: &mut TestAppContext) {
    let opened = OpenedOn::default();
    let stages = FakeStages {
        opened_on: Some(opened.clone()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home-reports-folded");
    let (workspace, cx) =
        fake_daemon::open_window(cx, home, Kept::Memory, Fakes::default(), stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    // A chat the thread opened reports, "this" a link in what it said,
    // and the thread thinks and replies.
    let pull = "https://github.com/acme/shop/pull/7";
    let report = Report {
        name: "Cart total".to_owned(),
        stands: Stands::Ended,
        said: Some(format!("[this]({pull}) is open.")),
        ci: Vec::new(),
    };
    let reports = Reports {
        of: vec![report],
        line: "A chat reported.".to_owned(),
    };
    hears(cx, &thread, Entry::Reports(reports));
    hears(cx, &thread, Entry::Thought("It ended.".to_owned()));
    hears(cx, &thread, Entry::Reply("Cart total ended.".to_owned()));

    let behind = Row::Cox {
        work: 3..5,
        shows: Some(5),
        live: false,
    };
    thread.read_with(cx, |view, _| {
        let words = behind.summary(view.conversation().entries());
        assert_eq!(words.as_deref(), Some("1 report · 1 thought"));
    });
    assert_eq!(rows(cx, &thread)[2..], [behind]);
    at(cx, &workspace, "bubble-5");
    for report in ["reports-3", "report-3-0", "report-said-3-0"] {
        let drawn = cx.debug_bounds(report);
        assert_eq!(drawn, None, "{report} is drawn among the messages");
    }

    click(cx, &workspace, "summary-3");

    assert_eq!(details(cx, &workspace, &thread), Some(3..5));
    let sheet = at(cx, &workspace, "details");
    for listed in ["detail-3", "report-3-0", "report-said-3-0", "detail-4"] {
        let listed = at(cx, &workspace, listed);
        assert!(sheet.contains(&listed.origin));
    }

    // A click on the chat's row puts what it said away, and shows it
    // again.
    let open = at(cx, &workspace, "detail-3").size.height;
    click(cx, &workspace, "report-3-0");
    let folded = at(cx, &workspace, "detail-3").size.height;
    assert!(folded < open, "{folded:?} under the row alone, of {open:?}");
    click(cx, &workspace, "report-3-0");
    assert_eq!(at(cx, &workspace, "detail-3").size.height, open);
    let said = at(cx, &workspace, "report-said-3-0");

    // A click on the link in what it said opens the link, and leaves the
    // details open.
    cx.simulate_click(
        point(said.origin.x + px(13. * 0.6 * 1.5), said.origin.y + px(5.)),
        Modifiers::none(),
    );
    settled(cx, &workspace);
    assert_eq!(opened.borrow().len(), 1);
    assert_eq!(opened.borrow()[0].1, pull);
    assert_eq!(details(cx, &workspace, &thread), Some(3..5));
}

#[gpui::test]
async fn the_details_follow_the_turn_as_it_runs_and_go_with_its_work(cx: &mut TestAppContext) {
    let (agents, workspace, thread, cx) = open_thread(cx).await;
    cx.simulate_input("slow");
    cx.simulate_keystrokes("enter");
    let agent = agents.borrow()[1].clone();
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    // The turn did nothing yet: there is nothing to open.
    let working = Row::Cox {
        work: 4..4,
        shows: None,
        live: true,
    };
    assert_eq!(
        rows(cx, &thread)[2..],
        [Row::Said { at: 3..4 }, working.clone()]
    );
    thread.read_with(cx, |view, _| {
        let words = working.summary(view.conversation().entries());
        assert_eq!(words.as_deref(), Some("At work"));
    });
    click(cx, &workspace, "summary-4");
    assert_eq!(details(cx, &workspace, &thread), None);

    hears(
        cx,
        &thread,
        Entry::Thought("Where is the total?".to_owned()),
    );
    click(cx, &workspace, "summary-4");
    assert_eq!(details(cx, &workspace, &thread), Some(4..5));
    assert_eq!(cx.debug_bounds("detail-5"), None);

    // What the turn does next is listed as it comes.
    hears(cx, &thread, Entry::Thought("In cart.rs.".to_owned()));
    assert_eq!(details(cx, &workspace, &thread), Some(4..6));
    at(cx, &workspace, "detail-5");

    // The daemon tells the turn whole, which thought nothing: with no
    // work left to list, the details go, and the input has the keys.
    agent.go_on();
    wait_for_turn(cx, &thread).await;
    let told = Row::Cox {
        work: 4..4,
        shows: Some(4),
        live: false,
    };
    assert_eq!(rows(cx, &thread)[2..], [Row::Said { at: 3..4 }, told]);
    assert_eq!(details(cx, &workspace, &thread), None);
    assert!(types_in(cx, &thread));
}

#[gpui::test]
async fn a_link_in_a_bubble_opens_the_link_alone_and_a_drag_selects(cx: &mut TestAppContext) {
    let opened = OpenedOn::default();
    let stages = FakeStages {
        opened_on: Some(opened.clone()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home-bubble-links");
    let (workspace, cx) =
        fake_daemon::open_window(cx, home, Kept::Memory, Fakes::default(), stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    // The reply reads "echo: think of this", "this" a link, under the
    // row of its thought.
    let slack = "https://acme.slack.com/archives/C1/p1700000000";
    let line = format!("think of [this]({slack})");
    say_and_click(cx, &workspace, &thread, &line, 16.5).await;

    assert_eq!(rows(cx, &thread).last().and_then(Row::details), Some(4..5));
    assert_eq!(opened.borrow().len(), 1);
    assert_eq!(opened.borrow()[0].1, slack);
    assert_eq!(details(cx, &workspace, &thread), None, "the link alone");

    // A drag over its words selects them, and opens nothing.
    let reply = at(cx, &workspace, "reply-5");
    let from = point(
        reply.origin.x + px(CHARACTER * 0.5),
        reply.origin.y + px(5.),
    );
    drag(cx, from, point(px(CHARACTER * 3.), px(0.)));
    settled(cx, &workspace);
    let selected = thread.read_with(cx, |view, _| view.selected_text());
    assert!(
        !selected.is_empty() && "echo: think".contains(&selected),
        "{selected:?} is selected"
    );
    assert_eq!(
        details(cx, &workspace, &thread),
        None,
        "a drag opens nothing"
    );
    assert_eq!(opened.borrow().len(), 1);
}

#[gpui::test]
async fn a_mark_of_the_ruler_puts_the_details_away(cx: &mut TestAppContext) {
    let (_store, _booked, workspace, cx) = open_woken(cx);
    settle_until(cx, |cx| marks(cx).len() == 5).await;
    let thread = thread(cx, &workspace);
    // The thread's first line, with which Cox tells the agent what the
    // thread is, and then one the agent thinks about.
    for line in ["hello Cox", "think"] {
        cx.simulate_input(line);
        cx.simulate_keystrokes("enter");
        wait_for_turn(cx, &thread).await;
    }
    let work = rows(cx, &thread).last().and_then(Row::details);
    let work = work.expect("the agent thought");
    let summary: &'static str = format!("summary-{}", work.start).leak();
    click(cx, &workspace, summary);
    assert_eq!(details(cx, &workspace, &thread), Some(work.clone()));

    // A turn that found something: the conversation goes to it.
    click(cx, &workspace, "pulse-mark-4");

    assert_eq!(details(cx, &workspace, &thread), None);
    thread.read_with(cx, |view, _| assert_eq!(view.marked(), Some(4)));
    assert!(has_keyboard(cx, &workspace), "the float keeps the keys");

    // A wake that found nothing: its run opens among the messages.
    thread.update(cx, |view, cx| view.show_entry(work.start, cx));
    click(cx, &workspace, summary);
    assert_eq!(details(cx, &workspace, &thread), Some(work));
    click(cx, &workspace, "pulse-mark-2");
    assert_eq!(details(cx, &workspace, &thread), None);
    let quiet = thread.read_with(cx, |view, _| view.quiet_shown());
    assert_eq!(quiet, [(0..4, true)]);
    at(cx, &workspace, "quiet-0");
}

#[gpui::test]
async fn what_cox_asks_is_answered_on_its_card_among_the_bubbles(cx: &mut TestAppContext) {
    let (agents, workspace, thread, cx) = open_thread(cx).await;
    let asked =
        |cx: &mut VisualTestContext| thread.read_with(cx, |view, _| view.conversation().asked_at());

    // Leave to edit a file: the card shows under the work that led to
    // it, and answered, it is one more of the work behind the reply.
    cx.simulate_input("think permission");
    cx.simulate_keystrokes("enter");
    settle_until(cx, |cx| asked(cx).is_some()).await;
    let asks = Row::Cox {
        work: 4..6,
        shows: Some(6),
        live: true,
    };
    assert_eq!(rows(cx, &thread)[2..], [Row::Said { at: 3..4 }, asks]);
    let float = at(cx, &workspace, "float");
    let option = at(cx, &workspace, "option-1");
    assert!(float.contains(&option.origin));
    at(cx, &workspace, "summary-4");
    click(cx, &workspace, "option-1");
    wait_for_turn(cx, &thread).await;
    let answered = Row::Cox {
        work: 4..7,
        shows: Some(7),
        live: false,
    };
    assert_eq!(rows(cx, &thread)[2..], [Row::Said { at: 3..4 }, answered]);
    assert_eq!(agents.borrow()[1].answers().len(), 1);

    // Questions: their card, in a row of its own.
    cx.simulate_input("questions");
    cx.simulate_keystrokes("enter");
    settle_until(cx, |cx| asked(cx).is_some()).await;
    assert_eq!(asked(cx), Some(9));
    let option = at(cx, &workspace, "question-9-1-option-1");
    assert!(float.contains(&option.origin));
    click(cx, &workspace, "question-9-1-option-1");
    click(cx, &workspace, "question-send-9");
    wait_for_turn(cx, &thread).await;
    let card = Row::Cox {
        work: 9..9,
        shows: Some(9),
        live: false,
    };
    assert_eq!(rows(cx, &thread)[4..6], [Row::Said { at: 8..9 }, card]);
    let told = thread.read_with(cx, |view, _| view.conversation().entries().to_vec());
    assert!(
        told.iter()
            .any(|entry| matches!(entry, Entry::Reply(reply) if reply.contains("question_1"))),
        "the answer went to the agent: {told:?}"
    );
}

#[gpui::test]
async fn a_chat_of_a_project_draws_its_timeline_as_it_did(cx: &mut TestAppContext) {
    let (_agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);
    cx.simulate_input("think tool twice");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &chat).await;

    // The work on the line, gathered under its row once the turn ended,
    // and the reply under it: no bubbles, no row of words.
    at(cx, &workspace, "work-1");
    at(cx, &workspace, "step-2");
    at(cx, &workspace, "step-3");
    at(cx, &workspace, "reply-4");
    for index in 0..5 {
        for message in ["said", "bubble", "summary"] {
            let drawn = drawn(cx, &workspace, format!("{message}-{index}"));
            assert_eq!(drawn, None, "{message}-{index} is drawn in a chat");
        }
    }
    chat.read_with(cx, |view, _| assert_eq!(view.details(), None));
}

const CONFIRM: &str = "Confirm before a merge.";
const JAPANESE: &str = "Report in Japanese.";
const SLACK: &str = "Read Slack, never post.";

/// What the human said in the thread that it learned [`JAPANESE`] from.
const SAID: &str = "\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{5831}\u{544a}\u{3057}\u{3066}";

/// Opens the window, its float open on the standing thread, whose store,
/// at the path answered, keeps two habits: [`CONFIRM`], which the human
/// wrote, and [`JAPANESE`], which the thread wrote from [`SAID`].
fn open_with_habits(
    cx: &mut TestAppContext,
) -> (Store, Asks, Entity<Workspace>, &mut VisualTestContext) {
    let path = scratch::made("store-habits").join("chats.sqlite");
    let store = Store::open(&path).unwrap();
    store.make_standing("Cox").unwrap();
    store.keep_habit(CONFIRM, &Wrote::Human, 10).unwrap();
    let learned = Wrote::Thread {
        said: SAID.to_owned(),
    };
    store.keep_habit(JAPANESE, &learned, 20).unwrap();
    let fakes = Fakes::default();
    let asks = fakes.asks.clone();
    let stages = FakeStages {
        made: Some(Made::default()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home");
    let (workspace, cx) = fake_daemon::open_window(cx, home, Kept::At(path), fakes, stages);
    // An input tells of the keyboard leaving it only in a window that
    // has the screen's.
    cx.update(|window, _| window.activate_window());
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    settled(cx, &workspace);
    (store, asks, workspace, cx)
}

/// The habits the float lists, each by its number and its text.
fn habits(cx: &mut VisualTestContext) -> Vec<(i64, String)> {
    cx.update(|window, cx| {
        let workspace = window.root::<Workspace>().flatten().expect("a workspace");
        let habits = workspace.read(cx).float().habits().to_vec();
        habits
            .into_iter()
            .map(|habit| (habit.id, habit.text))
            .collect()
    })
}

/// What the store keeps of the habits, each by its number, its text and
/// who wrote it.
fn kept_habits(store: &Store) -> Vec<(i64, String, Wrote)> {
    let habits = store.habits().unwrap();
    habits
        .into_iter()
        .map(|Habit { id, text, by, .. }| (id, text, by))
        .collect()
}

/// The habit whose text the human changes in the float, and what its
/// input holds; and what the input of a new habit holds, while the
/// habits are folded out.
fn typed(cx: &mut VisualTestContext) -> (Option<(i64, String)>, Option<String>) {
    cx.update(|window, cx| {
        let workspace = window.root::<Workspace>().flatten().expect("a workspace");
        let float = workspace.read(cx).float();
        (float.habit_edited(cx), float.habit_typed(cx))
    })
}

/// What the toggle in the float's head says.
fn toggle_says(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        let workspace = window.root::<Workspace>().flatten().expect("a workspace");
        workspace.read(cx).float().habits_label()
    })
}

#[gpui::test]
async fn the_human_s_habits_fold_out_under_the_head_with_what_the_thread_learned(
    cx: &mut TestAppContext,
) {
    let (_store, _asks, workspace, cx) = open_with_habits(cx);
    settle_until(cx, |cx| habits(cx).len() == 2).await;

    // Folded away, they cost the toggle alone, which counts them.
    let (head, toggle) = (
        at(cx, &workspace, "float-head"),
        at(cx, &workspace, "float-habits"),
    );
    assert!(head.contains(&toggle.origin) && head.contains(&toggle.bottom_right()));
    assert_eq!(toggle_says(cx), "Habits 2");
    assert_eq!(cx.debug_bounds("float-habits-panel"), None);
    assert_eq!(typed(cx), (None, None));

    click(cx, &workspace, "float-habits");

    // Between the ruler and the conversation, the first kept first.
    let (ruler, panel) = (
        at(cx, &workspace, "pulse"),
        at(cx, &workspace, "float-habits-panel"),
    );
    let float = at(cx, &workspace, "float");
    assert!(ruler.bottom() <= panel.top() && panel.bottom() < float.bottom());
    assert!(panel.size.height <= px(220.));
    let (first, second) = (
        at(cx, &workspace, "float-habit-1"),
        at(cx, &workspace, "float-habit-2"),
    );
    assert!(first.bottom() <= second.top());
    let new = at(cx, &workspace, "float-habit-new");
    assert!(second.bottom() <= new.top() && new.bottom() <= panel.bottom());
    workspace.read_with(cx, |workspace, _| {
        let says: Vec<_> = workspace
            .float()
            .habits()
            .iter()
            .map(cox::float::habits::says)
            .map(|says| (says.text.to_owned(), says.learned.map(str::to_owned)))
            .collect();
        assert_eq!(
            says,
            [
                (CONFIRM.to_owned(), None),
                (JAPANESE.to_owned(), Some(SAID.to_owned()))
            ]
        );
    });
    // Only the one the thread wrote says so, and from which words.
    assert_eq!(cx.debug_bounds("float-habit-learned-1"), None);
    assert_eq!(cx.debug_bounds("float-habit-from-1"), None);
    let learned = at(cx, &workspace, "float-habit-learned-2");
    let from = at(cx, &workspace, "float-habit-from-2");
    assert!(second.contains(&learned.center()) && second.contains(&from.center()));
    for button in [
        "float-habit-edit-1",
        "float-habit-remove-1",
        "float-habit-edit-2",
        "float-habit-remove-2",
    ] {
        assert!(panel.contains(&at(cx, &workspace, button).center()));
    }

    click(cx, &workspace, "float-habits");

    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| assert!(!workspace.float().habits_open()));
    assert_eq!(toggle_says(cx), "Habits 2");
}

#[gpui::test]
async fn the_human_keeps_changes_and_removes_a_habit_in_the_float(cx: &mut TestAppContext) {
    let (store, _asks, workspace, cx) = open_with_habits(cx);
    let learned = Wrote::Thread {
        said: SAID.to_owned(),
    };
    click(cx, &workspace, "float-habits");

    // A new one, kept with Enter, on one line, as the human's.
    click(cx, &workspace, "float-habit-new");
    cx.simulate_input("  Read Slack,  never post. ");
    cx.simulate_keystrokes("enter");

    settle_until(cx, |cx| habits(cx).len() == 3).await;
    assert_eq!(
        kept_habits(&store),
        [
            (1, CONFIRM.to_owned(), Wrote::Human),
            (2, JAPANESE.to_owned(), learned),
            (3, SLACK.to_owned(), Wrote::Human),
        ]
    );
    assert_eq!(typed(cx), (None, Some(String::new())), "its input is empty");
    at(cx, &workspace, "float-habit-3");
    // One that holds already, or none, keeps nothing.
    cx.simulate_input(CONFIRM);
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-a backspace enter");
    settled(cx, &workspace);
    assert_eq!(kept_habits(&store).len(), 3);

    // `Edit` puts the text in an input in the row, and Enter keeps what
    // the human made of it: the one the thread learned is theirs now.
    click(cx, &workspace, "float-habit-edit-2");
    assert_eq!(typed(cx).0, Some((2, JAPANESE.to_owned())));
    at(cx, &workspace, "float-habit-input-2");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input(
        "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}",
    );
    cx.simulate_keystrokes("enter");

    settle_until(cx, |cx| {
        habits(cx)[1].1
            == "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}"
    })
    .await;
    assert_eq!(
        kept_habits(&store)[1],
        (
            2,
            "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}"
                .to_owned(),
            Wrote::Human
        )
    );
    assert_eq!(typed(cx).0, None);
    assert!(has_keyboard(cx, &workspace), "the composer has the keys");

    // The keyboard leaving the input keeps what it holds, too.
    click(cx, &workspace, "float-habit-edit-1");
    cx.simulate_input(" Always.");
    click(cx, &workspace, "float-habit-new");

    settle_until(cx, |cx| {
        habits(cx)[0].1 == "Confirm before a merge. Always."
    })
    .await;
    assert_eq!(typed(cx).0, None);

    click(cx, &workspace, "float-habit-remove-1");

    settle_until(cx, |cx| habits(cx).len() == 2).await;
    assert_eq!(
        kept_habits(&store),
        [
            (
                2,
                "\u{5831}\u{544a}\u{306f}\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{66f8}\u{304f}\u{3002}"
                    .to_owned(),
                Wrote::Human
            ),
            (3, SLACK.to_owned(), Wrote::Human),
        ]
    );
    assert_eq!(toggle_says(cx), "Habits 2");
}

#[gpui::test]
async fn what_the_human_types_of_a_habit_stays_as_the_habits_change_under_them(
    cx: &mut TestAppContext,
) {
    let (store, asks, workspace, cx) = open_with_habits(cx);
    // The human said so in the thread, which changes the habits from
    // those words, as its agent would with its tools.
    let thread = thread(cx, &workspace);
    cx.simulate_input(SAID);
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;
    let thread_edits = |edit: HabitEdit| {
        let (answer, _) = tokio::sync::oneshot::channel();
        let thread = asks.borrow().last().expect("the thread's agent").clone();
        let said = SAID.to_owned();
        thread
            .send(ChatRequest::Habit { edit, said, answer })
            .unwrap();
    };
    let change = |text: &str| HabitEdit::Change {
        habit: 1,
        text: text.to_owned(),
    };
    click(cx, &workspace, "float-habits");
    click(cx, &workspace, "float-habit-new");
    cx.simulate_input("Read Slack");
    click(cx, &workspace, "float-habit-edit-1");

    // An input the human did not type in follows its habit.
    thread_edits(change("Confirm before each merge."));
    settle_until(cx, |cx| habits(cx)[0].1 == "Confirm before each merge.").await;
    assert_eq!(
        typed(cx),
        (
            Some((1, "Confirm before each merge.".to_owned())),
            Some("Read Slack".to_owned())
        )
    );

    // One they typed in keeps what they typed, as another habit comes
    // and as its own changes.
    cx.simulate_input(" Always.");
    let mine = "Confirm before each merge. Always.";
    let text = SLACK.to_owned();
    thread_edits(HabitEdit::Keep { text });
    settle_until(cx, |cx| habits(cx).len() == 3).await;
    thread_edits(change("Confirm before a release."));
    settle_until(cx, |cx| habits(cx)[0].1 == "Confirm before a release.").await;
    assert_eq!(
        typed(cx),
        (Some((1, mine.to_owned())), Some("Read Slack".to_owned()))
    );

    // Escape gives it up: the habit keeps the text it has, and the
    // float its keyboard.
    cx.simulate_keystrokes("escape");

    settled(cx, &workspace);
    assert_eq!(typed(cx), (None, Some("Read Slack".to_owned())));
    assert_eq!(kept_habits(&store)[0].1, "Confirm before a release.");
    assert!(has_keyboard(cx, &workspace));
    workspace.read_with(cx, |workspace, _| assert!(workspace.float().is_open()));

    // The change of a habit that is taken back ends.
    click(cx, &workspace, "float-habit-edit-2");
    cx.simulate_input(" Always.");
    thread_edits(HabitEdit::Remove { habit: 2 });
    settle_until(cx, |cx| habits(cx).len() == 2).await;
    assert_eq!(typed(cx), (None, Some("Read Slack".to_owned())));
    assert_eq!(kept_habits(&store).len(), 2);
    assert!(has_keyboard(cx, &workspace));
}

#[gpui::test]
async fn the_key_puts_the_float_away_from_an_input_of_the_habits_and_keeps_what_it_holds(
    cx: &mut TestAppContext,
) {
    let (store, _asks, workspace, cx) = open_with_habits(cx);
    click(cx, &workspace, "float-habits");
    click(cx, &workspace, "float-habit-edit-1");
    cx.simulate_input(" Always.");
    assert!(has_keyboard(cx, &workspace), "the float has the keys still");

    cx.simulate_keystrokes("secondary-j");

    settle_until(cx, |cx| {
        habits(cx)[0].1 == "Confirm before a merge. Always."
    })
    .await;
    assert_eq!(kept_habits(&store)[0].1, "Confirm before a merge. Always.");
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.float().is_open());
        assert!(
            workspace.float().habits_open(),
            "the habits stay folded out"
        );
    });
    // Summoned again, the composer has the keyboard, and Escape there
    // gives up nothing of the habits.
    cx.simulate_keystrokes("secondary-j");
    assert!(has_keyboard(cx, &workspace));
    cx.simulate_keystrokes("escape");
    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.float().is_open() && workspace.float().habits_open());
    });
}

#[gpui::test]
async fn an_input_of_a_habit_holds_no_more_than_a_habit_may_be_long(cx: &mut TestAppContext) {
    let (store, _asks, workspace, cx) = open_with_habits(cx);
    click(cx, &workspace, "float-habits");
    click(cx, &workspace, "float-habit-new");

    cx.simulate_input(&"\u{5b57}".repeat(320));

    settled(cx, &workspace);
    assert_eq!(typed(cx).1.map(|typed| typed.chars().count()), Some(300));
    cx.simulate_keystrokes("enter");
    settle_until(cx, |cx| habits(cx).len() == 3).await;
    assert_eq!(kept_habits(&store)[2].1, "\u{5b57}".repeat(300));
}

fn handed(label: &str) -> Attachment {
    Attachment {
        label: label.to_owned(),
        uri: "cox://region".to_owned(),
        text: "A region of Cox's window the human chose.".to_owned(),
        picture: None,
    }
}

fn attached(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> Vec<String> {
    view.read_with(cx, |view, _| {
        let attached = view.attached().iter();
        attached
            .map(|attachment| attachment.label.clone())
            .collect()
    })
}

#[gpui::test]
fn the_region_key_and_what_is_handed_go_to_the_float_while_it_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        cox::chat::hand::bind_keys(cx);
        cox::chat::region::bind_keys(cx);
    });
    let (_agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    assert!(has_keyboard(cx, &workspace));

    cx.dispatch_action(AddRegionToChat);
    at(cx, &workspace, "region-sheet");
    cx.simulate_keystrokes("escape");
    settled(cx, &workspace);
    assert_eq!(cx.debug_bounds("region-sheet"), None);
    assert!(
        has_keyboard(cx, &workspace),
        "the keyboard is back in the float"
    );

    cx.update(|_, cx| assert!(hand(handed("▭ first"), cx)));
    settled(cx, &workspace);
    assert_eq!(attached(cx, &thread), ["▭ first"]);
    assert_eq!(attached(cx, &chat), [""; 0], "the chat shown got none");
    assert!(has_keyboard(cx, &workspace));

    // With the keyboard in the chat shown, the float still open, what is
    // handed is the chat's.
    let input = chat.read_with(cx, Focusable::focus_handle);
    cx.update(|window, _| window.focus(&input));
    cx.update(|_, cx| assert!(hand(handed("▭ second"), cx)));
    settled(cx, &workspace);
    assert_eq!(attached(cx, &chat), ["▭ second"]);
    assert_eq!(attached(cx, &thread), ["▭ first"]);
}

#[gpui::test]
fn the_float_takes_a_region_with_no_chat_shown(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cox::chat::hand::bind_keys(cx);
        cox::chat::region::bind_keys(cx);
    });
    let home = scratch::folder("home-region");
    let (workspace, cx) = fake_daemon::open_window(
        cx,
        home,
        Kept::Memory,
        Fakes::default(),
        FakeStages::default(),
    );
    settled(cx, &workspace);
    workspace.read_with(cx, |workspace, _| assert!(workspace.shown().is_none()));
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);

    click(cx, &workspace, "start-region");
    at(cx, &workspace, "region-sheet");
    cx.simulate_keystrokes("escape");
    assert!(has_keyboard(cx, &workspace));

    cx.update(|_, cx| assert!(hand(handed("▭ Region"), cx)));
    settled(cx, &workspace);
    assert_eq!(attached(cx, &thread), ["▭ Region"]);
}

/// Where the "▭ region" of the chat `view` shows is, once its agent
/// listed its commands, whose button comes before it: before the float
/// is drawn, with a button of the same name.
fn region_button(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    view: &Entity<ChatView>,
) -> Point<Pixels> {
    let executor = cx.executor();
    executor.block_test(settle_until(cx, |cx| {
        view.read_with(cx, |view, _| !view.conversation().commands().is_empty())
    }));
    at(cx, workspace, "start-region").center()
}

/// Whether the input of the conversation `view` shows has the keyboard.
fn types_in(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> bool {
    cx.update(|window, cx| {
        let input = view.read(cx).input().focus_handle(cx);
        input.is_focused(window)
    })
}

#[gpui::test]
fn the_region_button_clicked_lays_the_sheet_for_its_own_chat(cx: &mut TestAppContext) {
    cx.update(cox::chat::region::bind_keys);
    let (_agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);
    // The chat's button, before the float is drawn over the stage with a
    // button of the same name.
    let chats_button = region_button(cx, &workspace, &chat);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);

    // The float's button, the keyboard in the chat shown.
    let input = chat.read_with(cx, Focusable::focus_handle);
    cx.update(|window, _| window.focus(&input));
    assert!(!has_keyboard(cx, &workspace));
    click(cx, &workspace, "start-region");
    at(cx, &workspace, "region-sheet");
    cx.simulate_keystrokes("escape");
    settled(cx, &workspace);
    assert_eq!(cx.debug_bounds("region-sheet"), None);
    assert!(types_in(cx, &thread), "the sheet was the thread's");

    // The chat's button, the keyboard in the float.
    assert!(has_keyboard(cx, &workspace));
    cx.simulate_click(chats_button, Modifiers::none());
    at(cx, &workspace, "region-sheet");
    cx.simulate_keystrokes("escape");
    settled(cx, &workspace);
    assert!(types_in(cx, &chat), "the sheet was the chat's");
    assert!(!has_keyboard(cx, &workspace));
    assert_eq!(attached(cx, &chat), [""; 0]);
    assert_eq!(attached(cx, &thread), [""; 0]);
}

#[gpui::test]
fn the_region_sheet_lies_over_the_float(cx: &mut TestAppContext) {
    cx.update(cox::chat::region::bind_keys);
    let (_agents, workspace, cx) = open(cx);
    let chat = shown(cx, &workspace);
    let chats_button = region_button(cx, &workspace, &chat);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    let float = at(cx, &workspace, "float").center();

    cx.simulate_click(chats_button, Modifiers::none());
    at(cx, &workspace, "region-sheet");
    // A click on the sheet is no region, and lifts it: over the float
    // too, which the sheet covers.
    cx.simulate_click(float, Modifiers::none());
    settled(cx, &workspace);
    assert!(types_in(cx, &chat), "the sheet took the click");
    assert!(!types_in(cx, &thread));
}

/// The fake agent's settings, set as `model` and `mode` say.
fn fake_settings(model: &str, mode: &str) -> Vec<Setting> {
    let choices = |ids: [(&str, &str); 2]| {
        ids.map(|(id, name)| Choice {
            id: id.to_owned(),
            name: name.to_owned(),
            description: None,
            group: None,
        })
        .to_vec()
    };
    vec![
        Setting {
            id: fake_agent::MODEL.to_owned(),
            name: "Model".to_owned(),
            description: None,
            category: Some("model".to_owned()),
            value: model.to_owned(),
            choices: choices([("large", "Large"), ("small", "Small")]),
        },
        Setting {
            id: fake_agent::MODE.to_owned(),
            name: "Mode".to_owned(),
            description: None,
            category: Some("mode".to_owned()),
            value: mode.to_owned(),
            choices: choices([("ask", "Ask"), ("plan", "Plan")]),
        },
    ]
}

/// Opens the window on a chat of Cox's own, over a daemon that keeps its
/// chats in the store answered, with the float open on the standing
/// thread, whose agent, started by a line, told its settings.
async fn open_kept<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (Store, Agents, Entity<Workspace>, &'a mut VisualTestContext) {
    let path = scratch::made(name).join("chats.sqlite");
    let store = Store::open(&path).unwrap();
    let fakes = Fakes::default();
    let agents = fakes.agents.clone();
    let stages = FakeStages {
        made: Some(Made::default()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home");
    let (workspace, cx) = fake_daemon::open_window(cx, home, Kept::At(path), fakes, stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-n");
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    let view = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &view).await;
    (store, agents, workspace, cx)
}

/// Has the human write `line` in the float, and waits for its turn to
/// end.
async fn says(cx: &mut VisualTestContext, view: &Entity<ChatView>, line: &'static str) {
    cx.simulate_input(line);
    cx.simulate_keystrokes("enter");
    cx.condition(view, move |view, _| {
        let said = Entry::Human(line.to_owned());
        view.conversation().state() == State::Idle && view.conversation().entries().contains(&said)
    })
    .await;
}

/// What the settings of the conversation `view` shows are set to.
fn set_to(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> Vec<Setting> {
    view.read_with(cx, |view, _| view.conversation().settings().to_vec())
}

/// What the list under the pill of `view` says choosing from it does.
fn switch_says(cx: &mut VisualTestContext, view: &Entity<ChatView>) -> Option<&'static str> {
    view.read_with(cx, |view, _| view.switch_says())
}

#[gpui::test]
async fn the_float_shows_the_pill_of_the_thread_and_a_model_chosen_there_is_set_on_its_session(
    cx: &mut TestAppContext,
) {
    let (store, agents, workspace, cx) = open_kept(cx, "store-pill").await;
    let chat = shown(cx, &workspace);
    let thread = thread(cx, &workspace);
    let kept = store.standing().unwrap().expect("the thread is kept").id;

    let float = at(cx, &workspace, "float");
    let pill = at(cx, &workspace, "settings");
    assert!(
        float.contains(&pill.origin) && float.contains(&pill.bottom_right()),
        "the pill {pill:?} is in the float {float:?}"
    );
    let head = at(cx, &workspace, "float-head");
    assert!(pill.top() >= head.bottom(), "it is under the head");

    click(cx, &workspace, "settings");
    click(cx, &workspace, "setting-0");
    assert_eq!(switch_says(cx, &thread), Some("Same session"));
    at(cx, &workspace, "settings-switch");
    // The list lies over the float and takes the click.
    click(cx, &workspace, "choice-1");
    cx.condition(&thread, |view, _| {
        view.conversation().settings()[0].value == "small"
    })
    .await;

    assert!(has_keyboard(cx, &workspace), "the composer keeps the keys");
    assert_eq!(set_to(cx, &thread), fake_settings("small", "ask"));
    assert_eq!(set_to(cx, &chat), fake_settings("large", "ask"));
    settle_until(cx, |_| {
        store.settings(kept).unwrap() == fake_settings("small", "ask")
    })
    .await;
    // The same session is set, and goes on.
    let agent = Arc::clone(&agents.borrow()[1]);
    assert_eq!(
        agent.settings_set(),
        [(fake_agent::MODEL.to_owned(), "small".to_owned())]
    );
    says(cx, &thread, "again").await;
    assert_eq!(agents.borrow().len(), 2);
    assert_eq!(agent.sessions_opened(), 1);
    assert_eq!(agent.prompts().len(), 2);
}

#[gpui::test]
async fn the_thread_switched_to_another_agent_in_the_float_goes_on_from_the_conversation(
    cx: &mut TestAppContext,
) {
    let (store, agents, workspace, cx) = open_kept(cx, "store-switch").await;
    let thread = thread(cx, &workspace);
    let kept = store.standing().unwrap().expect("the thread is kept").id;

    click(cx, &workspace, "settings");
    click(cx, &workspace, "agent");
    assert_eq!(switch_says(cx, &thread), Some("New session"));
    at(cx, &workspace, "settings-switch");
    click(cx, &workspace, "choice-1");
    cx.condition(&thread, |view, _| view.agent_id() == SECOND_AGENT)
        .await;
    cx.condition(&thread, |view, _| {
        !view.conversation().settings().is_empty()
    })
    .await;

    assert_eq!(store.agent(kept).unwrap().as_deref(), Some(SECOND_AGENT));
    assert_eq!(humans_lines(cx, &thread), ["hello Cox"]);
    let switched = Entry::Switched {
        from: FIRST_AGENT.to_owned(),
        to: SECOND_AGENT.to_owned(),
    };
    let entries = thread.read_with(cx, |view, _| view.conversation().entries().to_vec());
    assert!(entries.contains(&switched), "{entries:?}");
    assert!(has_keyboard(cx, &workspace), "the composer keeps the keys");

    // The other agent goes on from the conversation, told who said what.
    says(cx, &thread, "go on").await;
    let other = Arc::clone(agents.borrow().last().expect("the other agent started"));
    let prompt = other.prompts().concat();
    assert!(prompt.contains("[human]\nhello Cox"), "{prompt}");
    assert!(prompt.contains("go on"), "{prompt}");
}

#[gpui::test]
async fn the_thread_starts_again_on_the_agent_and_the_settings_chosen_for_it(
    cx: &mut TestAppContext,
) {
    let path = scratch::made("store-chosen").join("chats.sqlite");
    let store = Store::open(&path).unwrap();
    let kept = store.make_standing("Cox").unwrap().id;
    store.keep_agent(kept, SECOND_AGENT).unwrap();
    store
        .keep_settings(kept, &fake_settings("small", "plan"))
        .unwrap();
    // What the human chose last for a chat is not the thread's.
    store
        .keep_choice(SECOND_AGENT, fake_agent::MODEL, "large")
        .unwrap();
    let fakes = Fakes::default();
    let agents = fakes.agents.clone();
    let stages = FakeStages {
        made: Some(Made::default()),
        ..FakeStages::default()
    };
    let home = scratch::folder("home");
    let (workspace, cx) = fake_daemon::open_window(cx, home, Kept::At(path), fakes, stages);
    settled(cx, &workspace);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);

    // Before its agent starts, the pill says what was chosen.
    assert_eq!(
        thread.read_with(cx, |view, _| view.agent_id().to_owned()),
        SECOND_AGENT
    );
    assert_eq!(set_to(cx, &thread), fake_settings("small", "plan"));
    at(cx, &workspace, "settings");

    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    let agent = Arc::clone(agents.borrow().last().expect("its agent started"));
    let mut set = agent.settings_set();
    set.sort();
    assert_eq!(
        set,
        [
            (fake_agent::MODE.to_owned(), "plan".to_owned()),
            (fake_agent::MODEL.to_owned(), "small".to_owned()),
        ]
    );
    assert_eq!(set_to(cx, &thread), fake_settings("small", "plan"));
    assert_eq!(store.agent(kept).unwrap().as_deref(), Some(SECOND_AGENT));
}

#[gpui::test]
async fn a_model_chosen_for_the_thread_is_not_what_new_chats_start_with(cx: &mut TestAppContext) {
    let (store, _agents, workspace, cx) = open_kept(cx, "store-own-model").await;
    let thread = thread(cx, &workspace);
    let kept = store.standing().unwrap().expect("the thread is kept").id;

    click(cx, &workspace, "settings");
    click(cx, &workspace, "setting-0");
    click(cx, &workspace, "choice-1");
    cx.condition(&thread, |view, _| {
        view.conversation().settings()[0].value == "small"
    })
    .await;
    settle_until(cx, |_| {
        store.settings(kept).unwrap() == fake_settings("small", "ask")
    })
    .await;
    assert_eq!(store.choices(FIRST_AGENT).unwrap(), []);

    // A model chosen for a chat is what new chats start with.
    click(cx, &workspace, "float-hide");
    click(cx, &workspace, "settings");
    click(cx, &workspace, "setting-0");
    click(cx, &workspace, "choice-1");
    settle_until(cx, |_| {
        store.choices(FIRST_AGENT).unwrap() == [(fake_agent::MODEL.to_owned(), "small".to_owned())]
    })
    .await;
}

/// How many chats the thread's queue holds, as coxd last listed it.
fn queued(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> usize {
    workspace.read_with(cx, |workspace, _| workspace.float().queue().len())
}

/// Whether the sheet of the thread's queue is open.
fn queue_open(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> bool {
    settled(cx, workspace);
    workspace.read_with(cx, |workspace, _| workspace.float().queue_open())
}

/// How Cox stands, as `cox --inspect state` tells it.
fn state(cx: &mut VisualTestContext, workspace: &Entity<Workspace>) -> String {
    settled(cx, workspace);
    cx.update(|window, cx| cox::inspect::describe(workspace.read(cx), None, None, window, cx))
}

/// Opens a chat of Cox's own beside the float, which its first line
/// names `name`, sends it `line`, and shows another in its place before
/// its agent goes on: the view of the chat, which the human does not see
/// from then on, and its key. The name is no cue of the fake agent's,
/// as Cox names the chat to the thread's agent.
async fn open_unseen(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    name: &str,
    line: &str,
) -> (Entity<ChatView>, u64) {
    cx.simulate_keystrokes("secondary-n");
    let chat = shown(cx, workspace);
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &chat).await;
    cx.simulate_input(line);
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("secondary-n");
    settled(cx, workspace);
    let key = chat.read_with(cx, |view, _| view.key());
    (chat, key)
}

/// Waits until the chat `view` shows asks the human, and the thread's
/// queue holds `held` chats.
async fn wait_for_ask(
    cx: &mut VisualTestContext,
    workspace: &Entity<Workspace>,
    view: &Entity<ChatView>,
    held: usize,
) {
    settle_until(cx, |cx| {
        view.read_with(cx, |view, _| view.conversation().asked_at().is_some())
            && queued(cx, workspace) == held
    })
    .await;
}

/// As [`open_thread`], the human talking with the thread, beside two
/// chats they do not see, whose views and keys follow: `Cart`, whose
/// turn ended, and `Login`, which asks leave to edit a file. The float
/// has the keyboard.
async fn open_queued(
    cx: &mut TestAppContext,
) -> (
    Agents,
    Entity<Workspace>,
    Entity<ChatView>,
    [(Entity<ChatView>, u64); 2],
    &mut VisualTestContext,
) {
    let (agents, workspace, thread, cx) = open_thread(cx).await;
    let reported = open_unseen(cx, &workspace, "Cart", "slowly").await;
    let agent = Arc::clone(&agents.borrow()[2]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    agent.go_on();
    wait_for_turn(cx, &reported.0).await;
    let asks = open_unseen(cx, &workspace, "Login", "permission").await;
    wait_for_ask(cx, &workspace, &asks.0, 2).await;
    cx.simulate_keystrokes("secondary-j");
    assert!(has_keyboard(cx, &workspace));
    (agents, workspace, thread, [reported, asks], cx)
}

#[gpui::test]
async fn the_head_counts_what_is_held_and_shows_no_control_at_zero(cx: &mut TestAppContext) {
    let (agents, workspace, _thread, cx) = open_thread(cx).await;
    assert_eq!(queued(cx, &workspace), 0);
    assert_eq!(drawn(cx, &workspace, "float-queue".to_owned()), None);
    let told = state(cx, &workspace);
    assert!(
        told.contains("\n  Queue: empty, with no control in the head\n"),
        "{told}"
    );

    // A chat whose turn ends while the human talks with the thread is
    // held, and counted.
    let (reported, key) = open_unseen(cx, &workspace, "Cart", "slowly").await;
    let agent = Arc::clone(&agents.borrow()[2]);
    settle_until(cx, |_| agent.did(&Event::Held)).await;
    agent.go_on();
    wait_for_turn(cx, &reported).await;
    settle_until(cx, |cx| queued(cx, &workspace) == 1).await;
    let head = at(cx, &workspace, "float-head");
    let control = at(cx, &workspace, "float-queue");
    let habits = at(cx, &workspace, "float-habits");
    assert!(head.contains(&control.origin) && control.right() <= habits.left());
    let told = state(cx, &workspace);
    let counted = format!("\n  Queue 1, its sheet put away:\n    chat {key} \"Cart\": reported\n");
    assert!(told.contains(&counted), "{told}");

    // A chat that asks is counted with it, and comes first.
    let (asks, asking) = open_unseen(cx, &workspace, "Login", "permission").await;
    wait_for_ask(cx, &workspace, &asks, 2).await;
    workspace.read_with(cx, |workspace, _| {
        let keys: Vec<u64> = workspace.float().queue().iter().map(|q| q.key).collect();
        assert_eq!(keys, [asking, key]);
    });
    let told = state(cx, &workspace);
    assert!(
        told.contains("\n  Queue 2, its sheet put away:\n"),
        "{told}"
    );
    // The pill and how the thread stands say nothing of it.
    assert_eq!(pill(cx), Some(Pill::Sleeps { next: None }));
}

#[gpui::test]
async fn the_queue_opens_as_a_sheet_inside_the_float(cx: &mut TestAppContext) {
    let (_agents, workspace, thread, [(_, reported), (_, asks)], cx) = open_queued(cx).await;
    let float = at(cx, &workspace, "float");
    let head = at(cx, &workspace, "float-head");
    assert!(!queue_open(cx, &workspace));
    assert_eq!(cx.debug_bounds("queue"), None);

    click(cx, &workspace, "float-queue");

    assert!(queue_open(cx, &workspace));
    let sheet = at(cx, &workspace, "queue");
    assert!(
        float.contains(&sheet.origin) && float.contains(&sheet.bottom_right()),
        "the sheet lies inside the float: {sheet:?} in {float:?}"
    );
    assert!(sheet.top() >= head.bottom(), "the head stays in sight");
    // A row for each chat, the one that asks first, with its card.
    let row = |cx: &mut VisualTestContext, key: u64| {
        drawn(cx, &workspace, format!("queue-row-{key}")).expect("its row is drawn")
    };
    let (first, second) = (row(cx, asks), row(cx, reported));
    assert!(sheet.contains(&first.origin) && sheet.contains(&second.origin));
    assert!(first.bottom() <= second.top(), "{first:?} over {second:?}");
    let card = at(cx, &workspace, "option-1");
    assert!(first.contains(&card.origin), "{card:?} in {first:?}");
    let said = drawn(cx, &workspace, format!("queue-said-{reported}"));
    assert!(second.contains(&said.expect("what it said is drawn").origin));
    // The float is where it was, and keeps the keyboard, in the sheet.
    assert_eq!(at(cx, &workspace, "float"), float);
    assert!(has_keyboard(cx, &workspace));
    assert!(!types_in(cx, &thread), "the sheet has the keys");
    // The control puts it away again.
    click(cx, &workspace, "float-queue");
    assert!(!queue_open(cx, &workspace));
    assert!(types_in(cx, &thread));
}

/// As [`open_thread`], a turn of the thread running, beside a chat the
/// human does not see, `Login`, which asks leave to edit a file. The
/// float has the keyboard.
async fn open_at_work_beside_an_ask(
    cx: &mut TestAppContext,
) -> (
    Agents,
    Entity<Workspace>,
    Entity<ChatView>,
    &mut VisualTestContext,
) {
    let (agents, workspace, thread, cx) = open_thread(cx).await;
    cx.simulate_input("think wait");
    cx.simulate_keystrokes("enter");
    settle_until(cx, |cx| {
        thread.read_with(cx, |view, _| {
            let entries = view.conversation().entries();
            matches!(entries.last(), Some(Entry::Reply(reply)) if reply == "waiting")
        })
    })
    .await;
    // A chat comes to ask while the thread's turn runs: Cox tells the
    // thread's agent the line it was sent only with the human's next.
    let (asks, _) = open_unseen(cx, &workspace, "Login", "permission").await;
    wait_for_ask(cx, &workspace, &asks, 1).await;
    cx.simulate_keystrokes("secondary-j");
    assert!(runs(cx, &thread));
    (agents, workspace, thread, cx)
}

#[gpui::test]
async fn escape_closes_the_queue_and_stops_no_turn(cx: &mut TestAppContext) {
    type Closes = fn(&mut VisualTestContext, &Entity<Workspace>);
    let (agents, workspace, thread, cx) = open_at_work_beside_an_ask(cx).await;

    let ways: [(&str, Closes); 3] = [
        ("Escape", |cx, _| cx.simulate_keystrokes("escape")),
        ("the close control", |cx, workspace| {
            click(cx, workspace, "queue-close");
        }),
        ("the shade", |cx, workspace| {
            let shade = at(cx, workspace, "queue-shade");
            let beside = shade.origin + point(px(20.), px(10.));
            cx.simulate_click(beside, Modifiers::none());
        }),
    ];
    for (way, close) in ways {
        click(cx, &workspace, "float-queue");
        assert!(queue_open(cx, &workspace));
        assert!(!types_in(cx, &thread));

        close(cx, &workspace);

        assert!(!queue_open(cx, &workspace), "{way} closes");
        assert!(runs(cx, &thread), "{way} stops no turn");
        assert!(types_in(cx, &thread), "{way} gives the input the keys");
    }
    assert_eq!(agents.borrow()[1].cancels(), 0);

    // The float put away takes the sheet with it.
    click(cx, &workspace, "float-queue");
    click(cx, &workspace, "float-hide");
    assert!(!queue_open(cx, &workspace));
    click(cx, &workspace, "float-pill");
    assert!(!queue_open(cx, &workspace));
    assert!(types_in(cx, &thread));

    // With the sheet away, Escape stops the turn, as it did.
    cx.simulate_keystrokes("escape");
    wait_for_turn(cx, &thread).await;
    assert_eq!(agents.borrow()[1].cancels(), 1);
}

#[gpui::test]
async fn escape_closes_the_queue_the_human_came_back_to_and_stops_no_turn(cx: &mut TestAppContext) {
    type Returns = fn(&mut VisualTestContext, &Entity<Workspace>);
    let (agents, workspace, thread, cx) = open_at_work_beside_an_ask(cx).await;

    let ways: [(&str, Returns); 2] = [
        ("the key", |cx, workspace| {
            let beside = shown(cx, workspace).read_with(cx, Focusable::focus_handle);
            cx.update(|window, _| window.focus(&beside));
            assert!(!has_keyboard(cx, workspace));
            cx.simulate_keystrokes("secondary-j");
        }),
        ("a click on the head", |cx, workspace| {
            let head = at(cx, workspace, "float-head");
            cx.simulate_click(head.origin + point(px(60.), px(20.)), Modifiers::none());
        }),
    ];
    for (way, back) in ways {
        click(cx, &workspace, "float-queue");

        back(cx, &workspace);

        assert!(
            has_keyboard(cx, &workspace),
            "{way} gives the float the keys"
        );
        assert!(queue_open(cx, &workspace), "{way} leaves the sheet");
        assert!(!types_in(cx, &thread), "{way} types under no sheet");
        cx.simulate_keystrokes("escape");
        assert!(!queue_open(cx, &workspace), "Escape closes after {way}");
        assert!(runs(cx, &thread), "Escape stops no turn after {way}");
        assert!(types_in(cx, &thread));
    }
    assert_eq!(agents.borrow()[1].cancels(), 0);
}

#[gpui::test]
async fn the_queue_that_goes_by_itself_leaves_the_keyboard_in_the_chat_beside_it(
    cx: &mut TestAppContext,
) {
    let (_agents, workspace, thread, cx) = open_thread(cx).await;
    let (asks, asking) = open_unseen(cx, &workspace, "Login", "questions").await;
    wait_for_ask(cx, &workspace, &asks, 1).await;
    let at_entry = asks.read_with(cx, |view, _| view.conversation().asked_at().unwrap());
    cx.simulate_keystrokes("secondary-j");
    click(cx, &workspace, "float-queue");
    click(cx, &workspace, format!("queue-open-{asking}").leak());
    let named = |piece: &str| -> &'static str { format!("question-{at_entry}-{piece}").leak() };

    click(cx, &workspace, named("1-other"));
    cx.simulate_input("my own way");
    cx.simulate_keystrokes("enter");
    assert!(types_in(cx, &asks), "its own input has the keys");
    click(cx, &workspace, format!("question-send-{at_entry}").leak());
    settle_until(cx, |cx| {
        asks.read_with(cx, |view, _| view.conversation().asked_at().is_none())
    })
    .await;
    wait_for_turn(cx, &asks).await;

    assert!(!queue_open(cx, &workspace));
    assert!(
        types_in(cx, &asks),
        "the chat the human answers in keeps the keys"
    );
    assert!(!types_in(cx, &thread));
}

#[gpui::test]
async fn the_head_keeps_hide_inside_the_smallest_float(cx: &mut TestAppContext) {
    let (_agents, workspace, _thread, cx) = open_at_work_beside_an_ask(cx).await;
    let corner = at(cx, &workspace, "float-corner");
    drag(cx, corner.center(), point(px(-2000.), px(-2000.)));

    let float = at(cx, &workspace, "float");
    assert_eq!(
        (f32::from(float.size.width), f32::from(float.size.height)),
        cox::float::LEAST
    );
    let pieces: Vec<String> = ["float-says", "float-queue", "float-habits", "float-hide"]
        .into_iter()
        .map(|piece| format!("{piece} {:?}", at(cx, &workspace, piece)))
        .collect();
    let hide = at(cx, &workspace, "float-hide");
    assert!(
        float.contains(&hide.origin) && float.contains(&hide.bottom_right()),
        "{pieces:?} in {float:?}"
    );
}

#[gpui::test]
async fn a_chat_shown_in_a_folded_panel_has_its_card_in_the_queue(cx: &mut TestAppContext) {
    let (_agents, workspace, _thread, [_, (_, asking)], cx) = open_queued(cx).await;
    click(cx, &workspace, "float-queue");
    click(cx, &workspace, format!("queue-open-{asking}").leak());
    let row = |answered: &str| format!("    chat {asking} \"Login\": asks Edit x.txt{answered}\n");
    let told = state(cx, &workspace);
    assert!(
        told.contains(&row(", its card in the chat shown")),
        "{told}"
    );

    cx.dispatch_action(cox::workspace::ToggleChat);

    assert!(workspace.read_with(cx, |workspace, _| workspace.is_folded()));
    let told = state(cx, &workspace);
    assert!(told.contains(&row(", its card drawn to answer")), "{told}");
    let sheet = at(cx, &workspace, "queue");
    let option = at(cx, &workspace, "option-1");
    assert!(sheet.contains(&option.origin), "{option:?} in {sheet:?}");
}

#[gpui::test]
async fn a_card_in_the_queue_answers_the_chat_that_asks_not_the_thread(cx: &mut TestAppContext) {
    let (agents, workspace, thread, [_, (asks, asking)], cx) = open_queued(cx).await;
    click(cx, &workspace, "float-queue");
    let sheet = at(cx, &workspace, "queue");
    let option = at(cx, &workspace, "option-1");
    assert!(sheet.contains(&option.origin));

    click(cx, &workspace, "option-1");
    wait_for_turn(cx, &asks).await;

    let answers: Vec<usize> = agents
        .borrow()
        .iter()
        .map(|agent| agent.answers().len())
        .collect();
    assert_eq!(
        answers,
        [0, 0, 0, 0, 1, 0],
        "the chat that asked was answered"
    );
    thread.read_with(cx, |view, _| {
        assert_eq!(view.conversation().entries().len(), BEFORE);
    });
    // The chat shown and the float are as they were: its turn ended, the
    // chat is held as the other is, and the sheet stays.
    settle_until(cx, |cx| {
        let told = state(cx, &workspace);
        told.contains(&format!("    chat {asking} \"Login\": reported\n"))
    })
    .await;
    assert!(queue_open(cx, &workspace));
    assert!(has_keyboard(cx, &workspace));
    workspace.read_with(cx, |workspace, _| {
        assert_ne!(
            workspace.shown().map(cox::workspace::Chat::key),
            Some(asking)
        );
    });
}

#[gpui::test]
async fn an_answer_in_words_leaves_the_keyboard_in_the_queue_which_goes_once_it_is_empty(
    cx: &mut TestAppContext,
) {
    let (agents, workspace, thread, cx) = open_thread(cx).await;
    let (asks, _) = open_unseen(cx, &workspace, "Login", "questions").await;
    wait_for_ask(cx, &workspace, &asks, 1).await;
    let at_entry = asks.read_with(cx, |view, _| view.conversation().asked_at().unwrap());
    cx.simulate_keystrokes("secondary-j");
    click(cx, &workspace, "float-queue");
    let named = |piece: &str| -> &'static str { format!("question-{at_entry}-{piece}").leak() };

    // Their own answer, typed in the sheet: the input is the chat's, and
    // the keyboard comes back to the sheet as it closes.
    click(cx, &workspace, named("1-other"));
    let sheet = at(cx, &workspace, "queue");
    let input = at(cx, &workspace, "other-input");
    assert!(
        sheet.contains(&input.origin) && sheet.contains(&input.bottom_right()),
        "the input is in sight at the sheet's foot: {input:?} in {sheet:?}"
    );
    cx.simulate_input("my own way");
    cx.simulate_keystrokes("enter");
    assert!(queue_open(cx, &workspace));
    assert!(has_keyboard(cx, &workspace), "the float keeps the keys");
    assert!(!types_in(cx, &asks) && !types_in(cx, &thread));
    cx.simulate_input("typed nowhere");
    for view in [&asks, &thread] {
        let typed = view.read_with(cx, |view, cx| view.input().read(cx).text().to_owned());
        assert_eq!(typed, "");
    }

    // Sent, the chat asks no more: nothing is held, and the sheet goes,
    // the keyboard to the thread's input.
    let body = at(cx, &workspace, "queue-body");
    cx.simulate_event(ScrollWheelEvent {
        position: body.center(),
        delta: ScrollDelta::Lines(point(0., -1000.)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
    });
    let send = at(cx, &workspace, format!("question-send-{at_entry}").leak());
    assert!(body.contains(&send.center()), "{send:?} in {body:?}");
    click(cx, &workspace, format!("question-send-{at_entry}").leak());
    settle_until(cx, |cx| {
        asks.read_with(cx, |view, _| view.conversation().asked_at().is_none())
    })
    .await;
    wait_for_turn(cx, &asks).await;
    assert!(!queue_open(cx, &workspace));
    assert!(types_in(cx, &thread));
    let told = asks.read_with(cx, |view, _| view.conversation().entries().to_vec());
    assert!(
        told.iter()
            .any(|entry| matches!(entry, Entry::Reply(reply) if reply.contains("my own way"))),
        "the words went to the chat's agent: {told:?}"
    );
    assert_eq!(agents.borrow()[1].answers().len(), 0);
}

#[gpui::test]
async fn a_tall_request_of_the_thread_is_read_to_its_end_with_the_wheel(cx: &mut TestAppContext) {
    for (line, pieces) in [
        ("tall permission", 1),
        ("several permission", 3),
        ("wordy permission", 1),
    ] {
        let (_agents, workspace, thread, cx) = open_thread(cx).await;
        cx.simulate_input(line);
        cx.simulate_keystrokes("enter");
        wait_for_ask(cx, &workspace, &thread, 0).await;
        settled(cx, &workspace);
        let asked = thread.read_with(cx, |view, _| view.conversation().asked_at().unwrap());

        reads_to_the_end(cx, asked, pieces, fake_agent::TALL_LINES);
    }
}

#[gpui::test]
async fn a_tall_request_in_the_queue_is_read_to_its_end_and_answered(cx: &mut TestAppContext) {
    for (line, pieces) in [("tall permission", 1), ("several permission", 3)] {
        let (_agents, workspace, _thread, cx) = open_thread(cx).await;
        let (asks, _) = open_unseen(cx, &workspace, "Login", line).await;
        wait_for_ask(cx, &workspace, &asks, 1).await;
        cx.simulate_keystrokes("secondary-j");
        click(cx, &workspace, "float-queue");
        let asked = asks.read_with(cx, |view, _| view.conversation().asked_at().unwrap());
        settled(cx, &workspace);

        reads_to_the_end(cx, asked, pieces, fake_agent::TALL_LINES);

        // At its end, the wheel goes on to the sheet, down to the buttons.
        wheel(cx, format!("content-{asked}").leak(), 100_000.);
        let body = at(cx, &workspace, "queue-body");
        let allow = at(cx, &workspace, "option-1");
        assert!(
            body.contains(&allow.bottom_right()),
            "{allow:?} in {body:?}"
        );
        click(cx, &workspace, "option-1");
        settle_until(cx, |cx| {
            asks.read_with(cx, |view, _| view.conversation().asked_at().is_none())
        })
        .await;
    }
}

#[gpui::test]
async fn a_row_of_the_queue_goes_to_its_chat(cx: &mut TestAppContext) {
    let (_agents, workspace, thread, [(_, reported), (_, asking)], cx) = open_queued(cx).await;
    let shown_key = |cx: &mut VisualTestContext| {
        settled(cx, &workspace);
        workspace.read_with(cx, |workspace, _| {
            workspace.shown().map(cox::workspace::Chat::key)
        })
    };
    click(cx, &workspace, "float-queue");

    click(cx, &workspace, format!("queue-open-{reported}").leak());

    assert_eq!(shown_key(cx), Some(reported));
    assert!(queue_open(cx, &workspace), "the sheet stays");
    assert!(has_keyboard(cx, &workspace), "the float keeps the keys");
    assert!(!types_in(cx, &thread));

    // The chat that asks, shown, has its card in its conversation: the
    // sheet draws none of it.
    click(cx, &workspace, format!("queue-open-{asking}").leak());
    assert_eq!(shown_key(cx), Some(asking));
    let told = state(cx, &workspace);
    assert!(
        told.contains(&format!(
            "    chat {asking} \"Login\": asks Edit x.txt, its card in the chat shown\n"
        )),
        "{told}"
    );
    let sheet = at(cx, &workspace, "queue");
    let option = at(cx, &workspace, "option-1");
    assert!(!sheet.contains(&option.origin), "{option:?} in {sheet:?}");
    assert!(has_keyboard(cx, &workspace));
}

#[gpui::test]
async fn the_state_tells_the_queue(cx: &mut TestAppContext) {
    let (_agents, workspace, _thread, [(_, reported), (_, asking)], cx) = open_queued(cx).await;
    let rows = |answered: &str| {
        format!(
            "    chat {asking} \"Login\": asks Edit x.txt{answered}\n    \
             chat {reported} \"Cart\": reported\n"
        )
    };

    let told = state(cx, &workspace);
    let away = format!("\n  Queue 2, its sheet put away:\n{}", rows(""));
    assert!(told.contains(&away), "{told}");

    click(cx, &workspace, "float-queue");
    let told = state(cx, &workspace);
    let open = format!(
        "\n  Queue 2, its sheet open over the float:\n{}",
        rows(", its card drawn to answer")
    );
    assert!(told.contains(&open), "{told}");
}

#[gpui::test]
async fn the_command_the_human_writes_in_the_float_is_offered_over_its_input(
    cx: &mut TestAppContext,
) {
    let (_agents, workspace, cx) = open(cx);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;

    cx.simulate_input("/");

    let float = at(cx, &workspace, "float");
    let offered = at(cx, &workspace, "completions");
    assert!(float.intersects(&offered), "{offered:?} is over {float:?}");
    click(cx, &workspace, "completions");
    let line = thread.read_with(cx, |view, cx| view.input().read(cx).text().to_owned());
    assert_eq!(line, format!("/{} ", fake_agent::COMMAND));
}

#[gpui::test]
async fn the_files_the_human_points_to_in_the_float_are_listed_over_its_input(
    cx: &mut TestAppContext,
) {
    let (agents, workspace, cx) = open(cx);
    cx.simulate_keystrokes("secondary-j");
    let thread = thread(cx, &workspace);
    cx.simulate_input("hello Cox");
    cx.simulate_keystrokes("enter");
    wait_for_turn(cx, &thread).await;
    let folder = agents.borrow()[1].cwd().expect("the thread has a folder");
    std::fs::write(folder.join("notes.md"), "# Notes\n").unwrap();

    cx.simulate_input("@notes");

    settle_until(cx, |cx| cx.debug_bounds("completions").is_some()).await;
    let float = at(cx, &workspace, "float");
    let listed = at(cx, &workspace, "completions");
    assert!(float.intersects(&listed), "{listed:?} is over {float:?}");
}
