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
use cox::float::ruler::{Goes, Kind, Lane, Span};
use cox::float::{Kept as KeptFloat, Place};
use cox::workspace::Workspace;
use cox_core::entry::Attachment;
use cox_core::settings::{Choice, Setting};
use cox_core::store::{Habit, Store, Unseen, Wrote};
use coxd::agent::mcp::ChatRequest;
use coxd::chat::conversation::{Entry, State, Wake, WokenBy};
use coxd::daemon::wire::{HabitEdit, Pill};
use coxd::storage;
use fake_daemon::{
    Agents, Asks, FIRST_AGENT, FakeStages, Fakes, Kept, Made, OpenedOn, SECOND_AGENT, settle,
    settle_until, settled,
};
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
    point, px,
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
    KeptFloat { open: true, place }.write(&file).unwrap();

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
    let path = scratch::made("store-woken").join("chats.sqlite");
    let store = cox_core::store::Store::open(&path).unwrap();
    let thread = store.make_standing("Cox").unwrap().id;
    let now = jiff::Timestamp::now().as_millisecond();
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

const CONFIRM: &str = "Confirm before a merge.";
const JAPANESE: &str = "Report in Japanese.";
const SLACK: &str = "Read Slack, never post.";

/// What the human said in the thread that it learned [`JAPANESE`] from.
const SAID: &str = "日本語で報告して";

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
    cx.simulate_input("報告は日本語で書く。");
    cx.simulate_keystrokes("enter");

    settle_until(cx, |cx| habits(cx)[1].1 == "報告は日本語で書く。").await;
    assert_eq!(
        kept_habits(&store)[1],
        (2, "報告は日本語で書く。".to_owned(), Wrote::Human)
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
            (2, "報告は日本語で書く。".to_owned(), Wrote::Human),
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

    cx.simulate_input(&"字".repeat(320));

    settled(cx, &workspace);
    assert_eq!(typed(cx).1.map(|typed| typed.chars().count()), Some(300));
    cx.simulate_keystrokes("enter");
    settle_until(cx, |cx| habits(cx).len() == 3).await;
    assert_eq!(kept_habits(&store)[2].1, "字".repeat(300));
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
