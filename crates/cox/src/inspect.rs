//! Cox asked how it stands, and driven, by an agent that debugs it: one
//! that runs in a terminal, in a chat of another Cox, or on a machine with
//! no screen, where Cox runs on a display drawn in memory. It asks for
//! the state of the window, in words: the chats and how each stands, the
//! conversation shown, the input, the stage's tabs; takes a screenshot of
//! the window; and sends keys, text, clicks and drags as the human's, and GPUI's
//! actions by name, which reach the window whether it has the focus of
//! the screen or not; and pastes pictures as the human would, from a
//! pasteboard of its own, so that the human's clipboard stays theirs.
//!
//! The agent asks on a Unix socket, `run/inspect.sock` where this Cox keeps
//! what lasts (see [`coxd::host::storage`]), which a Cox started with
//! `--inspectable` opens as its window does, and speaks MCP on, as the
//! server of each chat's tools does (see [`coxd::agent::mcp`]). So `cox
//! --mcp <socket>` reaches it as an MCP server too, for an agent set up
//! with one. And `cox --inspect` is a
//! client of it, for an agent that has a shell: [`client`] asks the tools
//! of the Cox that keeps what lasts where this `cox` does, or where
//! `--data` says.

use std::fs;
use std::future::Future;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::thread;

use base64::Engine as _;
#[cfg(not(target_os = "macos"))]
use gpui::Bounds;
use gpui::{
    AnyView, App, AppContext as _, AsyncApp, Focusable as _, Keystroke, Modifiers, MouseButton,
    Pixels, Point, Window, WindowHandle, px,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use crate::ui::pasteboard::{self, Held};
use crate::workspace::Workspace;
use coxd::agent::mcp::{self, Answered, INVALID_PARAMS, Serves, answered};

pub mod client;
mod frames;
mod state;

pub use state::describe;

/// The option that runs `cox` as the client.
pub const OPTION: &str = "--inspect";

/// The option that has the app open the socket. Without it Cox opens
/// none: a process that reaches the socket reads the chats, and answers
/// a request for permission as the human.
pub const INSPECTABLE: &str = "--inspectable";

/// What a Cox started without [`INSPECTABLE`] logs once its window is
/// open, where one started with it opens the socket.
pub const NOT_ASKED_FOR: &str =
    "Cox answers no one how it stands: it was not started with --inspectable";

const STATE: &str = "state";
const SCREENSHOT: &str = "screenshot";
const KEY: &str = "key";
const TYPE: &str = "type";
const CLICK: &str = "click";
const DRAG: &str = "drag";
const ACTION: &str = "action";
const FRAMES: &str = "frames";
const PASTE: &str = "paste";

/// How long a paste waits for the pictures it handed a chat to be kept.
const KEEPING: std::time::Duration = std::time::Duration::from_secs(30);

/// How long a screenshot waits for the window to draw itself anew.
#[cfg(not(target_os = "macos"))]
const DRAWING: std::time::Duration = std::time::Duration::from_secs(10);

/// What a tool asks of the window.
enum Inquiry {
    /// How Cox stands, in words, with the conversation of the chat that
    /// goes by `chat`, or the chat shown.
    State {
        chat: Option<u64>,
        answer: oneshot::Sender<String>,
    },
    /// Where the window is on the screen, once it has drawn itself anew
    /// and shown what it drew.
    Drawn { answer: oneshot::Sender<Placed> },
    /// Keystrokes, as the human's; answers whether each was handled.
    Keys {
        keystrokes: Vec<Keystroke>,
        answer: oneshot::Sender<String>,
    },
    /// Clicks of `button`, `count` of them, at `at`, a point of the window,
    /// as the human's, told to the window from inside.
    #[cfg(target_os = "macos")]
    Click {
        at: Point<Pixels>,
        button: MouseButton,
        count: usize,
        answer: oneshot::Sender<Result<(), String>>,
    },
    /// A drag of the left button from `from` to `to`, points of the
    /// window, that turns the wheel there by `wheel` points, and holds
    /// there for `held` before it lets go, as the human's, told to the
    /// window from inside.
    #[cfg(target_os = "macos")]
    Drag {
        from: Point<Pixels>,
        to: Point<Pixels>,
        wheel: f32,
        held: std::time::Duration,
        answer: oneshot::Sender<Result<(), String>>,
    },
    /// A GPUI action, by its name, on what has the keyboard.
    Action {
        name: String,
        answer: oneshot::Sender<Result<String, String>>,
    },
    /// The keys that paste, with `held` as what the clipboard holds;
    /// answers what the chat shown was handed, once it is kept.
    Paste {
        held: Held,
        answer: oneshot::Sender<Result<String, String>>,
    },
}

/// Where the window is on the screen, as the screen is captured, and
/// clicked on.
struct Placed {
    /// Its bounds, in the screen's coordinates, in points.
    #[cfg(not(target_os = "macos"))]
    bounds: Bounds<Pixels>,
    /// How many pixels of the screen a point is.
    #[cfg(not(target_os = "macos"))]
    scale: f32,
    /// What the window server numbers it by.
    #[cfg(target_os = "macos")]
    number: Option<isize>,
}

/// What the tools know of Cox, past the window.
struct Known {
    devtools: Option<u16>,
}

/// Opens the socket, answering for `window`, until Cox quits. Without
/// a place to keep what lasts, or with the socket in another Cox's use,
/// Cox answers nowhere, and says so.
pub fn start(
    window: WindowHandle<Workspace>,
    devtools: Option<u16>,
    cef: cox_browser::Cef,
    cx: &mut App,
) {
    let Some(socket) = coxd::host::storage::path(coxd::host::storage::Kept::Inspect) else {
        tracing::error!("Cox cannot be asked how it stands: it has no place for the socket");
        return;
    };
    let listener = match unused(&socket).and_then(|()| mcp::listen(&socket)) {
        Ok(listener) => listener,
        Err(error) => {
            tracing::error!("Cox cannot be asked how it stands: {error:#}");
            return;
        }
    };
    let (asks, mut inquiries) = unbounded_channel::<Inquiry>();
    let inspector = Arc::new(Inspector {
        asks: asks.clone(),
        cef,
    });
    let span = tracing::info_span!("inspect");
    let stops = socket.clone();
    thread::spawn(move || {
        let _entered = span.enter();
        if let Err(error) = mcp::serve(listener, inspector, asks.closed()) {
            tracing::error!("Cox stopped answering how it stands: {error:#}");
        }
        let _ = fs::remove_file(&stops);
    });
    tracing::info!(socket = %socket.display(), "Cox answers how it stands");
    // Quitting ends the process before the thread gets to it, on macOS.
    cx.on_app_quit(move |_| {
        let _ = fs::remove_file(&socket);
        async {}
    })
    .detach();
    let known = Known { devtools };
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Some(inquiry) = inquiries.recv().await {
            // Not through the workspace: a key's action updates it.
            let _ = cx.update_window(window.into(), |root, window, cx| {
                answer(inquiry, &known, &root, window, cx);
            });
        }
    })
    .detach();
}

/// Makes sure no Cox answers at `socket`, taking away what a Cox that
/// ended without taking it away left there.
fn unused(socket: &std::path::Path) -> anyhow::Result<()> {
    match UnixStream::connect(socket) {
        Ok(_) => anyhow::bail!("another Cox answers at {}", socket.display()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => fs::remove_file(socket)
            .or_else(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(error)
                }
            })
            .map_err(|error| anyhow::anyhow!("cannot take away {}: {error}", socket.display())),
    }
}

/// Answers `inquiry` of `window`, whose root view is `root`.
fn answer(inquiry: Inquiry, known: &Known, root: &AnyView, window: &mut Window, cx: &mut App) {
    match inquiry {
        Inquiry::State { chat, answer } => {
            let told = match root.clone().downcast::<Workspace>() {
                Ok(workspace) => {
                    state::describe(workspace.read(cx), chat, known.devtools, window, cx)
                }
                Err(_) => "The window shows no workspace.".to_owned(),
            };
            let _ = answer.send(told);
        }
        #[cfg(target_os = "macos")]
        Inquiry::Drawn { answer } => {
            // A window that others cover draws nothing on its own. Drawn
            // now, in a task of its own once gpui lets go of the app, what
            // it draws is shown.
            window.refresh();
            let placed = placed(window, cx);
            let view = crate::ui::screen::ns_view(window);
            cx.spawn(async move |_| {
                if let Some(view) = view {
                    crate::ui::screen::draw_now(&view);
                }
                let _ = answer.send(placed);
            })
            .detach();
        }
        #[cfg(not(target_os = "macos"))]
        Inquiry::Drawn { answer } => {
            // The frame after the next comes once the next one is shown.
            window.refresh();
            window.on_next_frame(move |window, _| {
                window.on_next_frame(move |window, cx| {
                    let _ = answer.send(placed(window, cx));
                });
            });
        }
        Inquiry::Keys { keystrokes, answer } => {
            let mut told = Vec::new();
            for keystroke in keystrokes {
                let handled = window.dispatch_keystroke(keystroke.clone(), cx);
                told.push(format!(
                    "{keystroke}: {}",
                    if handled { "handled" } else { "not handled" }
                ));
            }
            let _ = answer.send(told.join("\n"));
        }
        #[cfg(target_os = "macos")]
        Inquiry::Click {
            at,
            button,
            count,
            answer,
        } => {
            // In a task of its own, as `Drawn`: the view tells gpui of each
            // event, which gpui takes only once it lets go of the app.
            let view = crate::ui::screen::ns_view(window);
            cx.spawn(async move |_| {
                let clicked = view
                    .ok_or_else(|| "the window has no view".to_owned())
                    .and_then(|view| crate::ui::screen::click(&view, at, button, count));
                let _ = answer.send(clicked);
            })
            .detach();
        }
        #[cfg(target_os = "macos")]
        Inquiry::Drag {
            from,
            to,
            wheel,
            held,
            answer,
        } => {
            use crate::ui::screen::{self, Drag};
            let view = screen::ns_view(window);
            cx.spawn(async move |cx| {
                let dragged = async {
                    let view = view.ok_or_else(|| "the window has no view".to_owned())?;
                    screen::drag(&view, from, Drag::Press)?;
                    for step in 1..=DRAG_STEPS {
                        let along = f32::from(step) / f32::from(DRAG_STEPS);
                        cx.background_executor().timer(DRAG_STEP).await;
                        screen::drag(&view, from + (to - from) * along, Drag::Move)?;
                    }
                    if wheel != 0.0 {
                        cx.background_executor().timer(DRAG_STEP).await;
                        screen::wheel(&view, to, wheel)?;
                    }
                    cx.background_executor().timer(held).await;
                    screen::drag(&view, to, Drag::Release)
                };
                let _ = answer.send(dragged.await);
            })
            .detach();
        }
        Inquiry::Action { name, answer } => {
            let _ = answer.send(act(&name, window, cx));
        }
        Inquiry::Paste { held, answer } => paste(held, answer, root, window, cx),
    }
}

/// Pastes `held` with the keys the human pastes with, into the input of
/// the chat shown, and answers what the chat was handed once its
/// pictures are kept. It pastes only what the chat takes from `held`, and
/// only while its input has the keyboard: a paste nothing takes from what
/// was staged goes on to the clipboard's text, which is the human's.
fn paste(
    held: Held,
    answer: oneshot::Sender<Result<String, String>>,
    root: &AnyView,
    window: &mut Window,
    cx: &mut App,
) {
    let view = root
        .clone()
        .downcast::<Workspace>()
        .ok()
        .and_then(|workspace| workspace.read(cx).shown()?.view().cloned());
    if held.clone().pictures().is_empty() {
        let _ = answer.send(Err(
            "Nothing was pasted: none of that is a picture by its name.".to_owned(),
        ));
        return;
    }
    let Some(view) = view.filter(|view| view.read(cx).input().focus_handle(cx).is_focused(window))
    else {
        let _ = answer.send(Err(
            "Nothing was pasted: give the input of the chat shown the keyboard first, \
            as with a click on it."
                .to_owned(),
        ));
        return;
    };
    pasteboard::stage(held, cx);
    let keys = Keystroke::parse("secondary-v").expect("the keys that paste are keys");
    window.dispatch_keystroke(keys, cx);
    if pasteboard::unstage(cx).is_some() {
        let _ = answer.send(Err("Nothing took the paste.".to_owned()));
        return;
    }
    cx.spawn(async move |cx| {
        let waited = std::time::Instant::now();
        loop {
            let Ok((arriving, handed)) =
                view.read_with(cx, |view, _| (view.arriving(), state::handed(view)))
            else {
                let _ = answer.send(Err("the chat is gone".to_owned()));
                return;
            };
            if arriving == 0 || waited.elapsed() > KEEPING {
                let _ = answer.send(Ok(format!("Pasted.\n{handed}")));
                return;
            }
            cx.background_executor()
                .timer(std::time::Duration::from_millis(20))
                .await;
        }
    })
    .detach();
}

#[cfg(not(target_os = "macos"))]
fn placed(window: &Window, cx: &App) -> Placed {
    Placed {
        bounds: crate::ui::screen::window_bounds(window, cx),
        scale: window.scale_factor(),
    }
}

#[cfg(target_os = "macos")]
fn placed(window: &Window, _cx: &App) -> Placed {
    Placed {
        number: crate::ui::screen::window_number(window),
    }
}

/// Dispatches the action named `name`, by its full name, as
/// `cox::NewChat`, or the end of it when only one action's ends so.
fn act(name: &str, window: &mut Window, cx: &mut App) -> Result<String, String> {
    let named: Vec<&str> = cx
        .all_action_names()
        .iter()
        .copied()
        .filter(|full| *full == name || full.ends_with(&format!("::{name}")))
        .collect();
    let full = match named.as_slice() {
        [full] => *full,
        [] => {
            return Err(format!(
                "no action {name}; the actions are {}",
                cx.all_action_names().join(", ")
            ));
        }
        many => return Err(format!("{name} could be {}", many.join(" or "))),
    };
    let action = cx
        .build_action(full, None)
        .map_err(|error| format!("{full} cannot be built: {error}"))?;
    window.dispatch_action(action, cx);
    Ok(format!("Dispatched {full}."))
}

/// The server's tools: each asks the window, and answers what it said.
struct Inspector {
    asks: UnboundedSender<Inquiry>,
    /// The browser, whose pages the `frames` tool tells of.
    cef: cox_browser::Cef,
}

impl Serves for Inspector {
    fn tools(&self) -> Value {
        tools()
    }

    fn call<'a>(
        &'a self,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Answered> + Send + 'a>> {
        Box::pin(self.call(params))
    }
}

impl Inspector {
    async fn call(&self, params: &Value) -> Answered {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let arguments = params.get("arguments").unwrap_or(&Value::Null);
        let done = match name {
            STATE => {
                let chat = arguments.get("chat").and_then(Value::as_u64);
                self.ask(|answer| Inquiry::State { chat, answer })
                    .await
                    .map(Ok)
            }
            SCREENSHOT => {
                return Ok(match self.screenshot().await? {
                    Ok(png) => json!({
                        "content": [{ "type": "image", "data": png, "mimeType": "image/png" }],
                        "isError": false,
                    }),
                    Err(text) => answered(&text, true),
                });
            }
            KEY => self.keys(arguments).await,
            TYPE => self.types(arguments).await,
            CLICK => self.click(arguments).await,
            DRAG => self.drag(arguments).await,
            ACTION => {
                let name = string(arguments, "name")?;
                self.ask(|answer| Inquiry::Action { name, answer }).await
            }
            PASTE => match held(arguments)? {
                Ok(held) => self.ask(|answer| Inquiry::Paste { held, answer }).await,
                Err(error) => Ok(Err(error)),
            },
            FRAMES => {
                let over = arguments
                    .get("seconds")
                    .and_then(Value::as_f64)
                    .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
                    .map_or(frames::OVER, |seconds| {
                        std::time::Duration::from_secs_f64(seconds.min(60.0))
                    });
                let mut told =
                    frames::tell(over, &crate::app::busy::seen(over), &self.cef.kept_up(over));
                told.push_str(&crate::app::hang::told());
                Ok(Ok(told))
            }
            _ => return Err((INVALID_PARAMS, format!("no tool {name}"))),
        }?;
        Ok(match done {
            Ok(text) => answered(&text, false),
            Err(text) => answered(&text, true),
        })
    }

    /// Asks the window what `inquiry` asks with the answer's sender, and
    /// answers what it answered, or the error of a window that is gone.
    async fn ask<T>(
        &self,
        inquiry: impl FnOnce(oneshot::Sender<T>) -> Inquiry,
    ) -> Result<T, (i64, String)> {
        let (sender, answer) = oneshot::channel();
        let gone = || (mcp::INTERNAL_ERROR, "the window is gone".to_owned());
        self.asks.send(inquiry(sender)).map_err(|_| gone())?;
        answer.await.map_err(|_| gone())
    }

    async fn keys(&self, arguments: &Value) -> Result<Result<String, String>, (i64, String)> {
        let keys = string(arguments, "keys")?;
        let mut keystrokes = Vec::new();
        for key in keys.split_whitespace() {
            match Keystroke::parse(key) {
                Ok(keystroke) => keystrokes.push(keystroke),
                Err(error) => return Ok(Err(error.to_string())),
            }
        }
        if keystrokes.is_empty() {
            return Ok(Err("no keys given".to_owned()));
        }
        self.ask(|answer| Inquiry::Keys { keystrokes, answer })
            .await
            .map(Ok)
    }

    async fn types(&self, arguments: &Value) -> Result<Result<String, String>, (i64, String)> {
        let text = string(arguments, "text")?;
        let keystrokes: Vec<Keystroke> = text
            .chars()
            .map(|character| Keystroke {
                modifiers: Modifiers::none(),
                key: if character == '\n' {
                    "enter".to_owned()
                } else {
                    character.to_string()
                },
                key_char: Some(character.to_string()),
            })
            .collect();
        let count = keystrokes.len();
        self.ask(|answer| Inquiry::Keys { keystrokes, answer })
            .await?;
        Ok(Ok(format!("Typed {count} characters.")))
    }

    /// Clicks on the window: on macOS from inside it, so that the screen's
    /// pointer stays the human's; elsewhere through `xdotool`, on a display
    /// of Cox's own.
    async fn click(&self, arguments: &Value) -> Result<Result<String, String>, (i64, String)> {
        let number = |name: &str| {
            arguments
                .get(name)
                .and_then(Value::as_f64)
                .ok_or_else(|| (INVALID_PARAMS, format!("{name} is a number")))
        };
        #[expect(clippy::cast_possible_truncation, reason = "a point of the window")]
        let at = Point::new(px(number("x")? as f32), px(number("y")? as f32));
        let button = match arguments.get("button").and_then(Value::as_str) {
            None | Some("left") => MouseButton::Left,
            Some("middle") => MouseButton::Middle,
            Some("right") => MouseButton::Right,
            Some(other) => return Ok(Err(format!("no button {other}: left, right or middle"))),
        };
        let count = arguments
            .get("count")
            .and_then(Value::as_u64)
            .map_or(1, |count| usize::try_from(count.clamp(1, 3)).unwrap_or(1));
        // What is clicked is found on the frame drawn last.
        let placed = match self.drawn().await? {
            Ok(placed) => placed,
            Err(error) => return Ok(Err(error)),
        };
        #[cfg(target_os = "macos")]
        let clicked = {
            let _ = placed;
            self.ask(|answer| Inquiry::Click {
                at,
                button,
                count,
                answer,
            })
            .await?
        };
        #[cfg(not(target_os = "macos"))]
        let clicked = {
            tokio::task::spawn_blocking(move || click(&placed, at, button, count))
                .await
                .map_err(|error| (mcp::INTERNAL_ERROR, error.to_string()))?
        };
        Ok(clicked.map(|()| format!("Clicked at {}, {}.", f32::from(at.x), f32::from(at.y))))
    }

    /// Drags the left button across the window, and holds it at the end
    /// for the seconds asked, as [`Self::click`] clicks.
    async fn drag(&self, arguments: &Value) -> Result<Result<String, String>, (i64, String)> {
        let number = |name: &str| {
            arguments
                .get(name)
                .and_then(Value::as_f64)
                .ok_or_else(|| (INVALID_PARAMS, format!("{name} is a number")))
        };
        #[expect(clippy::cast_possible_truncation, reason = "points of the window")]
        let (from, to) = (
            Point::new(px(number("x")? as f32), px(number("y")? as f32)),
            Point::new(px(number("to_x")? as f32), px(number("to_y")? as f32)),
        );
        let held = arguments
            .get("seconds")
            .and_then(Value::as_f64)
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .map_or(std::time::Duration::ZERO, |seconds| {
                std::time::Duration::from_secs_f64(seconds.min(60.0))
            });
        #[expect(clippy::cast_possible_truncation, reason = "a turn of the wheel")]
        let wheel = arguments
            .get("wheel")
            .and_then(Value::as_f64)
            .filter(|wheel| wheel.is_finite())
            .unwrap_or(0.0) as f32;
        let placed = match self.drawn().await? {
            Ok(placed) => placed,
            Err(error) => return Ok(Err(error)),
        };
        #[cfg(target_os = "macos")]
        let dragged = {
            let _ = placed;
            self.ask(|answer| Inquiry::Drag {
                from,
                to,
                wheel,
                held,
                answer,
            })
            .await?
        };
        #[cfg(not(target_os = "macos"))]
        let dragged = tokio::task::spawn_blocking(move || drag(&placed, from, to, wheel, held))
            .await
            .map_err(|error| (mcp::INTERNAL_ERROR, error.to_string()))?;
        Ok(dragged.map(|()| {
            format!(
                "Dragged from {}, {} to {}, {}.",
                f32::from(from.x),
                f32::from(from.y),
                f32::from(to.x),
                f32::from(to.y)
            )
        }))
    }

    /// Where the window is, once it shows a frame drawn now.
    async fn drawn(&self) -> Result<Result<Placed, String>, (i64, String)> {
        #[cfg(target_os = "macos")]
        return Ok(Ok(self.ask(|answer| Inquiry::Drawn { answer }).await?));
        #[cfg(not(target_os = "macos"))]
        {
            let woken = tokio::task::spawn_blocking(crate::ui::screen::wake)
                .await
                .map_err(|error| (mcp::INTERNAL_ERROR, error.to_string()))?;
            if let Err(error) = woken {
                return Ok(Err(error));
            }
            // A software renderer takes seconds to draw its first frame.
            let drawn = self.ask(|answer| Inquiry::Drawn { answer });
            match tokio::time::timeout(DRAWING, drawn).await {
                Ok(placed) => Ok(Ok(placed?)),
                Err(_) => Ok(Err(format!(
                    "the window drew nothing in {} s",
                    DRAWING.as_secs()
                ))),
            }
        }
    }

    /// Captures the window, as the screen shows it, and answers it as an
    /// image.
    async fn screenshot(&self) -> Result<Result<String, String>, (i64, String)> {
        let placed = match self.drawn().await? {
            Ok(placed) => placed,
            Err(error) => return Ok(Err(error)),
        };
        #[cfg(target_os = "macos")]
        let captured = tokio::task::spawn_blocking(move || {
            placed
                .number
                .ok_or_else(|| "the window has no number with the window server".to_owned())
                .and_then(crate::ui::screen::capture_window)
        })
        .await
        .map_err(|error| (mcp::INTERNAL_ERROR, error.to_string()))?;
        #[cfg(not(target_os = "macos"))]
        let captured = tokio::task::spawn_blocking(move || {
            crate::ui::screen::capture(placed.bounds, placed.scale)
        })
        .await
        .map_err(|error| (mcp::INTERNAL_ERROR, error.to_string()))?;
        Ok(captured.map(|png| base64::engine::general_purpose::STANDARD.encode(png)))
    }
}

/// Clicks `button` `count` times at `position` of
/// the window placed as `placed`, through `xdotool`, which moves the
/// pointer there and presses, as the human would.
#[cfg(not(target_os = "macos"))]
fn click(
    placed: &Placed,
    position: Point<Pixels>,
    button: MouseButton,
    count: usize,
) -> Result<(), String> {
    let button = match button {
        MouseButton::Right => 3,
        MouseButton::Middle => 2,
        _ => 1,
    };
    let x = (f32::from(placed.bounds.origin.x) + f32::from(position.x)) * placed.scale;
    let y = (f32::from(placed.bounds.origin.y) + f32::from(position.y)) * placed.scale;
    let ran = std::process::Command::new("xdotool")
        .args(["mousemove", "--sync"])
        .arg(format!("{}", x.round()))
        .arg(format!("{}", y.round()))
        .args(["click", "--repeat", &count.to_string(), "--delay", "80"])
        .arg(button.to_string())
        .output()
        .map_err(|error| format!("cannot run xdotool: {error}"))?;
    if !ran.status.success() {
        return Err(format!(
            "xdotool failed: {}",
            String::from_utf8_lossy(&ran.stderr).trim()
        ));
    }
    Ok(())
}

/// Drags the left button from `from` to `to` of the window placed as
/// `placed`, turns the wheel there by about `wheel` points, and holds it
/// there for `held`, through `xdotool`, as [`click`] clicks.
#[cfg(not(target_os = "macos"))]
fn drag(
    placed: &Placed,
    from: Point<Pixels>,
    to: Point<Pixels>,
    wheel: f32,
    held: std::time::Duration,
) -> Result<(), String> {
    let on_screen = |position: Point<Pixels>| {
        let x = (f32::from(placed.bounds.origin.x) + f32::from(position.x)) * placed.scale;
        let y = (f32::from(placed.bounds.origin.y) + f32::from(position.y)) * placed.scale;
        [format!("{}", x.round()), format!("{}", y.round())]
    };
    let xdotool = |args: &[&str]| {
        let ran = std::process::Command::new("xdotool")
            .args(args)
            .output()
            .map_err(|error| format!("cannot run xdotool: {error}"))?;
        if ran.status.success() {
            Ok(())
        } else {
            Err(format!(
                "xdotool failed: {}",
                String::from_utf8_lossy(&ran.stderr).trim()
            ))
        }
    };
    let [x, y] = on_screen(from);
    xdotool(&[
        "mousemove",
        "--sync",
        x.as_str(),
        y.as_str(),
        "mousedown",
        "1",
    ])?;
    for step in 1..=DRAG_STEPS {
        let along = f32::from(step) / f32::from(DRAG_STEPS);
        std::thread::sleep(DRAG_STEP);
        let [x, y] = on_screen(from + (to - from) * along);
        xdotool(&["mousemove", "--sync", x.as_str(), y.as_str()])?;
    }
    if wheel != 0.0 {
        // X turns the wheel a notch at a time, of about a line.
        let notches = (wheel.abs() / 40.0).ceil().max(1.0).to_string();
        let button = if wheel > 0.0 { "5" } else { "4" };
        xdotool(&["click", "--repeat", notches.as_str(), button])?;
    }
    std::thread::sleep(held);
    xdotool(&["mouseup", "1"])
}

/// How many moves a drag takes from where it starts to where it ends, and
/// how long between them.
const DRAG_STEPS: u16 = 10;
const DRAG_STEP: std::time::Duration = std::time::Duration::from_millis(16);

/// What `arguments` have a paste hold in place of the clipboard: the
/// files `files` names, as copied in the Finder, or the bytes of the file
/// `image` names, as a picture copied; or why the file cannot be read.
fn held(arguments: &Value) -> Result<Result<Held, String>, (i64, String)> {
    let files = arguments.get("files").and_then(Value::as_array);
    let image = arguments.get("image").and_then(Value::as_str);
    match (files, image) {
        (Some(files), None) if !files.is_empty() => {
            let files = files
                .iter()
                .map(|file| file.as_str().map(PathBuf::from))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| (INVALID_PARAMS, "files are paths".to_owned()))?;
            Ok(Ok(Held {
                files,
                ..Held::default()
            }))
        }
        (None, Some(image)) => Ok(fs::read(image)
            .map(|bytes| Held {
                image: Some(bytes),
                ..Held::default()
            })
            .map_err(|error| format!("{image}: {error}"))),
        _ => Err((
            INVALID_PARAMS,
            "give files, a list of paths, or image, a path".to_owned(),
        )),
    }
}

/// The string `arguments` gives as `name`.
fn string(arguments: &Value, name: &str) -> Result<String, (i64, String)> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| (INVALID_PARAMS, format!("{name} is a string")))
}

/// The tools, as a client learns of them.
fn tools() -> Value {
    json!([
        {
            "name": STATE,
            "description": "How Cox stands, in words: where it keeps what lasts and this run's \
                log, the window, the chats as the list shows them, and one chat in full: what \
                it waits for, as its input shows while empty, its input, its stage's tabs, and \
                its conversation, entry by entry.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "chat": {
                        "type": "integer",
                        "description": "The chat to tell in full, by the number it goes by in \
                            the list of chats; the chat shown unless given.",
                    },
                },
            },
        },
        {
            "name": SCREENSHOT,
            "description": "A screenshot of the window, as the screen shows it, as a PNG image.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": KEY,
            "description": "Presses keys, as the human would, on what has the keyboard in the \
                window: one or more keystrokes separated by spaces, each as GPUI writes them, \
                such as \"ctrl-n\", \"enter\", \"escape\", \"cmd-shift-tab\" or \"a\". \
                \"secondary\" is cmd on macOS and ctrl elsewhere. Answers whether each was \
                handled.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "keys": { "type": "string", "description": "The keystrokes, separated by spaces." },
                },
                "required": ["keys"],
            },
        },
        {
            "name": TYPE,
            "description": "Types text, as the human would, into what has the keyboard in the \
                window, a character at a time; a newline presses Enter.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "The text to type." },
                },
                "required": ["text"],
            },
        },
        click_tool(),
        drag_tool(),
        paste_tool(),
        {
            "name": ACTION,
            "description": "Dispatches one of GPUI's actions by name, as a key bound to it would, \
                on what has the keyboard: by its full name, such as \"cox::NewChat\", or the \
                end of it when only one action's ends so.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                },
                "required": ["name"],
            },
        },
        {
            "name": FRAMES,
            "description": "How the window kept up lately, for finding where it stuck as the \
                human used it, and when, to read what the log said then: each while the \
                window's thread, which draws the window and on macOS gives CEF its turns, was \
                busy for 100 ms or more, with what when Cox knows; and each page of the \
                stages, by its address, with how many times the wheel scrolled it, how many \
                pictures CEF painted of it, and the waits of 50 ms or more from a turn of the \
                wheel to the next picture, which the human sees as the page sticking. A page \
                the wheel cannot scroll further, at its end, paints nothing either. Last, the \
                files of samples of what each of Cox's threads was doing while the window's \
                thread stuck for 3 s or more, of this run and earlier ones, the newest first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "seconds": { "type": "number", "description": "How far back to look, up to 60; 10 unless given." },
                },
            },
        },
    ])
}

/// The tool that clicks, as a client learns of it.
fn paste_tool() -> Value {
    json!({
        "name": PASTE,
        "description": "Pastes pictures into the input of the chat shown, which has to have \
            the keyboard, with the keys the human pastes with, as if the clipboard held what \
            is given: files, as copied in the Finder, or a picture's bytes, as a screenshot \
            copied. The human's clipboard is neither read nor written. The pictures go with \
            the chat's next line. Answers what the chat was handed, once they are kept.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "files": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The absolute paths of the files copied.",
                },
                "image": {
                    "type": "string",
                    "description": "The absolute path of a file whose bytes are the picture \
                        copied.",
                },
            },
        },
    })
}

fn click_tool() -> Value {
    json!({
        "name": CLICK,
        "description": "Clicks at a point of the window, in points from its top left corner, \
            as the screenshot shows it (divide by the scale the state names on a screen that \
            draws a point with several pixels), as the human would. The window hears of it \
            from inside: the screen's pointer does not move.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "x": { "type": "number" },
                "y": { "type": "number" },
                "button": { "type": "string", "enum": ["left", "right", "middle"], "description": "Left unless given." },
                "count": { "type": "integer", "description": "How many times: 2 for a double click." },
            },
            "required": ["x", "y"],
        },
    })
}

/// The tool that drags, as a client learns of it.
fn drag_tool() -> Value {
    json!({
        "name": DRAG,
        "description": "Drags the left button from a point of the window to another, as \
            click takes them, in a few moves, turns the wheel at the end if asked, and \
            holds it there for the seconds given before it lets go, as the human would. \
            The end may be outside the window, as the human's pointer goes in a drag.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "x": { "type": "number" },
                "y": { "type": "number" },
                "to_x": { "type": "number" },
                "to_y": { "type": "number" },
                "seconds": { "type": "number", "description": "How long it holds at the end, up to 60; none unless given." },
                "wheel": { "type": "number", "description": "Points the wheel turns at the end, toward the end of what scrolls there, or toward its start when negative; none unless given." },
            },
            "required": ["x", "y", "to_x", "to_y"],
        },
    })
}

/// Where the socket is, where this Cox keeps what lasts.
#[must_use]
pub fn socket() -> Option<PathBuf> {
    coxd::host::storage::path(coxd::host::storage::Kept::Inspect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_workflow_waits_for_what_a_cox_not_asked_for_logs() {
        let workflow = include_str!("../../../.github/workflows/release.yml");
        assert!(workflow.contains(&format!("opened='{NOT_ASKED_FOR}'")));
    }

    #[test]
    fn the_tools_are_those_the_client_knows() {
        let tools = tools();
        let names: Vec<&str> = tools
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                STATE, SCREENSHOT, KEY, TYPE, CLICK, DRAG, PASTE, ACTION, FRAMES
            ]
        );
        for name in names {
            let words: &[&str] = match name {
                STATE | SCREENSHOT | FRAMES => &[name],
                KEY => &[name, "ctrl-n"],
                TYPE => &[name, "hello"],
                CLICK => &[name, "1", "2"],
                DRAG => &[name, "1", "2", "3", "-4", "0.5", "-300"],
                PASTE => &[name, "image", "shot.png"],
                _ => &[name, "cox::NewChat"],
            };
            let words: Vec<String> = words.iter().map(|&word| word.to_owned()).collect();
            assert!(
                matches!(client::Call::parse(&words), Ok(client::Call::Tool { name: called, .. }) if called == name),
                "{name}"
            );
        }
    }
}
