//! What the human sees of a window that has not opened yet (see
//! [`coxd::daemon::client`]): a small window of its own, saying that Cox
//! stops a coxd of an older build, which does not stop by itself while a
//! chat of its is at work, or that Cox did not open, and why.
//!
//! The window that starts has not started CEF yet, which is to start
//! after coxd and before GPUI, so it shows this in a process of its own,
//! `cox [--behind] --waiting-for-coxd`, which runs GPUI alone. It tells
//! that process what to show, a [`Told`] a line of JSON on its standard
//! input. Once its standard input closes, as when coxd took the window,
//! the process ends, as it does once the human closes its window or
//! quits it.

use std::io::{BufRead as _, Write as _};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};

use coxd::daemon::client::Waiting;
use coxd::theme::{DIM, FAILED, FOREGROUND, GROUND, UI_FONT};
use gpui::{
    App, Application, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, size,
};
use serde::{Deserialize, Serialize};

use crate::ui::button::{Kind, button};

/// What the command line says to be the window that shows the waiting.
pub const OPTION: &str = "--waiting-for-coxd";

/// What the waiting window is told to show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Told {
    /// That Cox stops a coxd of an older build, and opens once it has.
    Stopping,
    /// That the window does not open, and why.
    Failed(String),
}

/// The waiting window, as the window that starts shows it: started once
/// there is something to show.
pub struct Shown {
    behind: bool,
    process: Option<Process>,
    /// What it was told last.
    told: Option<Told>,
    /// Whether it could not start, which the human is told otherwise.
    unshown: bool,
}

/// The process of the waiting window.
struct Process {
    child: Child,
    input: Option<ChildStdin>,
}

impl Shown {
    /// No window yet, which opens behind the other apps' windows when
    /// `behind`, as the window that starts would.
    #[must_use]
    pub fn new(behind: bool) -> Self {
        Self {
            behind,
            process: None,
            told: None,
            unshown: false,
        }
    }

    /// Tells the window to show `told`, starting it first.
    fn tell(&mut self, told: &Told) {
        if self.told.as_ref() == Some(told) {
            return;
        }
        self.told = Some(told.clone());
        if self.process.is_none() && !self.unshown {
            match self.start() {
                Ok(process) => self.process = Some(process),
                Err(error) => {
                    tracing::error!("the waiting window does not open: {error}");
                    self.unshown = true;
                    notify(told);
                }
            }
        }
        let Some(input) = self
            .process
            .as_mut()
            .and_then(|process| process.input.as_mut())
        else {
            return;
        };
        let Ok(mut line) = serde_json::to_vec(told) else {
            return;
        };
        line.push(b'\n');
        if let Err(error) = input.write_all(&line) {
            tracing::warn!("the waiting window cannot be told: {error}");
        }
    }

    /// Starts the window's process.
    fn start(&self) -> std::io::Result<Process> {
        let mut command = Command::new(std::env::current_exe()?);
        if self.behind {
            command.arg("--behind");
        }
        let mut child = command
            .arg(OPTION)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take();
        Ok(Process { child, input })
    }

    /// Shows that the window does not open, and why, until the human
    /// closes the waiting window, if it is open.
    pub fn failed(self, why: &str) {
        if self.process.is_some() {
            self.refused(why);
        }
    }

    /// Shows that the window does not open, and why, until the human
    /// closes the waiting window, which opens for it: what coxd refused
    /// is the human's to mend, and one who opened Cox from the Dock sees
    /// nothing else of it.
    pub fn refused(mut self, why: &str) {
        self.tell(&Told::Failed(why.to_owned()));
        if let Some(process) = &mut self.process {
            let _ = process.child.wait();
        }
    }
}

impl Waiting for Shown {
    fn stopping(&mut self) {
        self.tell(&Told::Stopping);
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some(mut process) = self.process.take() {
            // Its standard input closes, and it ends.
            process.input = None;
            let _ = process.child.wait();
        }
    }
}

/// Tells the human what the waiting window would show for `told`, where
/// it could not open: in a notification, on macOS.
fn notify(told: &Told) {
    let said = match told {
        Told::Failed(why) => format!("Cox did not open: {why}"),
        Told::Stopping => "Cox stops coxd, which is of an older build, and opens once it has \
                           started again."
            .to_owned(),
    };
    eprintln!("cox: {said}");
    #[cfg(target_os = "macos")]
    {
        let shown = Command::new("osascript")
            .arg("-e")
            .arg(format!(
                "display notification \"{}\" with title \"Cox\"",
                said.replace('\\', "\\\\").replace('"', "\\\"")
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Err(error) = shown {
            tracing::error!("the human is not told: {error}");
        }
    }
}

/// Runs the waiting window, as `cox --waiting-for-coxd` does, behind the
/// other apps' windows when `behind`, until its standard input closes or
/// the human closes it.
///
/// # Panics
///
/// When its threads or its window do not start.
pub fn run(behind: bool) -> ExitCode {
    let (heard, mut told) = tokio::sync::mpsc::unbounded_channel();
    std::thread::Builder::new()
        .name("told".to_owned())
        .spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<Told>(&line) {
                    Ok(told) => {
                        if heard.send(Some(told)).is_err() {
                            return;
                        }
                    }
                    Err(error) => tracing::error!("the waiting window was told {line}: {error}"),
                }
            }
            let _ = heard.send(None);
        })
        .expect("the thread that hears the window that starts starts");
    Application::new().run(move |cx: &mut App| {
        #[cfg(target_os = "macos")]
        if behind {
            crate::app::no_dock_icon();
        }
        let bounds = Bounds::centered(None, size(px(460.), px(300.)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    focus: !behind,
                    ..Default::default()
                },
                |_, cx| cx.new(|_| View::default()),
            )
            .expect("the waiting window opens");
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.spawn(async move |cx| {
            while let Some(Some(next)) = told.recv().await {
                let shown = window.update(cx, |view, window, cx| {
                    window.set_window_title(view_title(&next));
                    view.told = Some(next);
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
        if !behind {
            cx.activate(true);
        }
    });
    ExitCode::SUCCESS
}

/// The title of the waiting window as it shows `told`.
fn view_title(told: &Told) -> &'static str {
    match told {
        Told::Stopping => "Cox stops coxd",
        Told::Failed(_) => "Cox did not open",
    }
}

/// The waiting window's view.
#[derive(Default)]
struct View {
    told: Option<Told>,
}

impl Render for View {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let heading = |told: &Told| {
            div()
                .text_size(px(15.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(FOREGROUND))
                .child(view_title(told))
        };
        let body = div().flex().flex_col().gap_3().flex_1();
        let (body, buttons) = match &self.told {
            None => (body, div()),
            Some(told @ Told::Stopping) => (
                body.child(heading(told)).child(
                    div().text_size(px(13.)).text_color(rgb(DIM)).child(
                        "coxd, which runs the chats, is of an older build. The chats at work \
                         are cut, and go on by themselves once coxd has started again. The \
                         window opens then.",
                    ),
                ),
                div(),
            ),
            Some(told @ Told::Failed(why)) => (
                body.child(heading(told)).child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(FAILED))
                        .child(why.clone()),
                ),
                div().flex().justify_end().child(
                    button("waiting-quit", "Quit", Kind::Quiet)
                        .on_click(cx.listener(|_, _, _, cx| cx.quit())),
                ),
            ),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_5()
            .pt(px(36.))
            .bg(rgb(GROUND))
            .font_family(UI_FONT)
            .child(body)
            .child(buttons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_waiting_window_is_told_goes_as_a_line() {
        for told in [Told::Stopping, Told::Failed("coxd did not stop".to_owned())] {
            let line = serde_json::to_string(&told).unwrap();
            assert!(!line.contains('\n'));
            assert_eq!(serde_json::from_str::<Told>(&line).unwrap(), told);
        }
    }

    #[gpui::test]
    fn a_window_that_did_not_open_says_why_and_can_be_quit(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| View::default());
        view.update(cx, |view, cx| {
            view.told = Some(Told::Stopping);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("waiting-quit").is_none());

        view.update(cx, |view, cx| {
            view.told = Some(Told::Failed("coxd did not stop".to_owned()));
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("waiting-quit").is_some());
    }
}
