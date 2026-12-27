//! The language servers on the settings screen: Cox's, then those the
//! human names in their own `servers.json`, where Cox keeps what lasts,
//! as a list and the detail of the one chosen there (see
//! [`registry`](super::registry)).
//!
//! Whether Cox starts a server is its switch, which the file keeps,
//! leaving what else it says of the server (see [`Listing::turn_off`]).
//! `BINARY` lists the programs of the server on this machine and the one
//! Cox gets (see [`crate::stage::files::servers::binary`]), and a click on one
//! has it run from then on (see [`coxd::programs::binaries::choose`]).
//!
//! `Override` holds the command the human writes for a server, on one
//! line, as a shell takes it (see [`coxd::programs::agents::line`]), which Enter
//! keeps, as the keyboard leaving it does: one of Cox's then runs it in
//! place of what Cox gets, until the command is emptied. "Remove" takes
//! one of the human's out of the file, and `Custom…` adds one, by its
//! name, its languages and its command. A project's own `servers.json`
//! goes over all of these, for its code alone.
//!
//! The file stays what Cox goes by: what the section keeps it writes to it
//! at once, leaving what else it gives of each server, as its settings,
//! and it reads it again as it changes (see [`ServersSection::reread`]).

use cox_editor::lsp::{Server, Servers};
use gpui::{
    AnyElement, App, Context, Entity, Focusable, Subscription, Window, div, prelude::*, px,
};

use super::form;
use super::registry::{self, Item, Registered, Registry, Selection, Switch};
use super::words::{Part, Words};
use crate::stage::files::servers;
use crate::stage::files::servers::listing::{self, Listing, Named};
use crate::ui::controls::button::Kind;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use coxd::programs::agents::line;
use coxd::programs::binaries::{self, Binary, Choice};
use coxd::reading::theme::FAILED;

/// The language servers Cox knows, as a list and the detail of one.
pub struct ServersSection {
    registry: Registry,
    servers: Vec<Shown>,
    /// Why the human's `servers.json` cannot be read, when it cannot.
    unreadable: Option<String>,
    /// Why what the human last switched or chose is not kept.
    failed: Option<String>,
    /// The command under `Override` of the server shown.
    command: Entity<LineInput>,
    /// What it holds when nothing in it waits to be kept.
    saved: String,
    /// The name, the languages and the command of `Custom`.
    custom: [Entity<LineInput>; 3],
    /// Why what `Override`, or `Custom`, holds is not kept.
    told: Option<String>,
    words: Words,
    _subscriptions: [Subscription; 5],
}

/// A server as the files have it.
struct Shown {
    /// As it runs, or would were it on.
    server: Server,
    /// Whether it is one of Cox's.
    of_cox: bool,
    off: bool,
    /// The command the human's file gives it, if it gives one.
    command: Option<Vec<String>>,
}

/// The servers to show, as Cox's and the human's `servers.json` have them,
/// leaving any project's out: Cox's, in their order, then the human's own.
fn shown(listing: &Listing) -> Vec<Shown> {
    let user = listing::file().ok();
    let (servers, _) = Servers::of_files(user.as_deref());
    let built_in = Servers::built_in();
    let of_cox = |name: &str| built_in.all().iter().any(|server| server.name == name);
    let cox = built_in.all().iter().map(|server| server.name.clone());
    let own = listing.names().into_iter().filter(|name| !of_cox(name));
    cox.chain(own)
        .filter_map(|name| {
            let on = servers.all().iter().map(|server| (server, false));
            let off = servers.off().iter().map(|server| (server, true));
            let (server, off) = on.chain(off).find(|(server, _)| server.name == name)?;
            let command = match listing.named(&name) {
                Named::Given(command) => command,
                Named::No | Named::Off => None,
            };
            Some(Shown {
                server: server.clone(),
                of_cox: of_cox(&name),
                off,
                command,
            })
        })
        .collect()
}

impl ServersSection {
    /// The section, with the servers as the files have them now, writing
    /// what it says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &str, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| {
                let mut input = LineInput::new(cx);
                input.set_placeholder(&placeholder, cx);
                input
            })
        };
        let command = input("program arguments…", cx);
        let custom = [
            input("my-server", cx),
            input("ruby", cx),
            input("solargraph stdio", cx),
        ];
        let kept = cx.subscribe(&command, |section, _, Submitted, cx| section.save(cx));
        let left = cx.subscribe(&command, |section, _, Blurred, cx| section.keep_typed(cx));
        let [name, languages, program] = custom
            .each_ref()
            .map(|input| cx.subscribe(input, |section, _, Submitted, cx| section.add(cx)));
        let mut section = Self {
            registry: Registry::new("servers", "Server", cx),
            servers: Vec::new(),
            unreadable: None,
            failed: None,
            command,
            saved: String::new(),
            custom,
            told: None,
            words,
            _subscriptions: [kept, left, name, languages, program],
        };
        section.read(cx);
        section.look_at(true, cx);
        section
    }

    /// Reads the human's `servers.json` again, as it changed, showing each
    /// server as it has it now, and looks for their programs again; a
    /// command changed and not kept stays as the human left it.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.read(cx);
        self.look_at(false, cx);
    }

    /// Shows each server as the files have it now.
    fn read(&mut self, cx: &mut Context<Self>) {
        let listing = match Listing::read() {
            Ok(listing) => {
                self.unreadable = None;
                listing
            }
            Err(error) => {
                self.unreadable = Some(format!("{error:#}"));
                Listing::default()
            }
        };
        self.servers = shown(&listing);
        if !self.changed(cx) {
            self.fill(cx);
        }
        cx.notify();
    }

    /// Looks for the programs of every server, off the window's thread,
    /// asking each its version when `versions` says to, and shows what it
    /// finds.
    fn look_at(&mut self, versions: bool, cx: &mut Context<Self>) {
        let all: Vec<Server> = (self.servers.iter())
            .map(|shown| shown.server.clone())
            .collect();
        registry::off_window(
            move || {
                let binaries: Vec<(String, Binary)> = all
                    .iter()
                    .map(|server| (server.name.clone(), servers::binary(server)))
                    .collect();
                if versions {
                    registry::versioned(binaries)
                } else {
                    binaries.into_iter().collect()
                }
            },
            |section: &mut Self, binaries, cx| {
                section.registry.take(binaries);
                cx.notify();
            },
            cx,
        );
    }

    /// Keeps what the inputs hold that is not kept, as when the screen
    /// closes.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        if self.custom_texts(cx).iter().all(|text| !text.is_empty()) {
            self.add(cx);
        }
    }

    /// The servers as the list shows them.
    fn items(&self) -> Vec<Item> {
        self.servers
            .iter()
            .map(|shown| Item {
                key: shown.server.name.clone(),
                name: shown.server.name.clone(),
                sub: shown.server.languages.join(", "),
                tags: Vec::new(),
                switch: if shown.off { Switch::Off } else { Switch::On },
            })
            .collect()
    }

    /// The server the detail shows, unless it shows `Custom`.
    fn shown(&self) -> Option<&Shown> {
        let items = self.items();
        let key = &self.registry.selected(&items)?.key;
        self.servers.iter().find(|shown| shown.server.name == *key)
    }

    /// The command under `Override`, as the input holds it.
    fn text(&self, cx: &App) -> String {
        self.command.read(cx).text().trim().to_owned()
    }

    /// The name, the languages and the command of `Custom`, as the inputs
    /// hold them.
    fn custom_texts(&self, cx: &App) -> [String; 3] {
        self.custom
            .each_ref()
            .map(|input| input.read(cx).text().trim().to_owned())
    }

    /// Whether the input under `Override` holds what is not kept.
    fn changed(&self, cx: &App) -> bool {
        self.text(cx) != self.saved
    }

    /// Shows under `Override` the command the human's file gives the
    /// server shown, and, while it gives none, faintly the one Cox runs.
    fn fill(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown();
        let kept = shown
            .and_then(|shown| shown.command.as_deref())
            .map_or_default(line::joined);
        let runs = shown.map_or_default(|shown| line::joined(&shown.server.command));
        self.command.update(cx, |input, cx| {
            input.set_text(&kept, cx);
            input.set_placeholder(&runs, cx);
        });
        self.saved = kept;
    }

    /// Says `told` under `Override`, as why what it holds is not kept.
    fn tell(&mut self, told: impl Into<String>, cx: &mut Context<Self>) {
        self.told = Some(told.into());
        cx.notify();
    }

    /// Keeps the command under `Override` when it is not kept, as when
    /// the keyboard leaves it.
    fn keep_typed(&mut self, cx: &mut Context<Self>) {
        if self.changed(cx) {
            self.save(cx);
        }
    }

    /// Changes the human's `servers.json` as `change` does, then shows the
    /// servers as it has them, and whether it did, saying why when it did
    /// not.
    fn change(&mut self, change: impl FnOnce(&mut Listing), cx: &mut Context<Self>) -> bool {
        let kept = Listing::read().and_then(|mut listing| {
            change(&mut listing);
            listing.keep()
        });
        if let Err(error) = kept {
            self.tell(format!("{error:#}"), cx);
            return false;
        }
        self.told = None;
        // What the input holds is what was kept, or is to be shown anew.
        self.saved = self.text(cx);
        self.reread(cx);
        true
    }

    /// Keeps the command under `Override` for the server shown in the
    /// human's `servers.json`; emptied, one of Cox's runs as Cox has it
    /// again.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown() else {
            return;
        };
        let (name, off) = (shown.server.name.clone(), shown.off);
        let command = match line::split(&self.text(cx)) {
            Ok(command) => command,
            Err(why) => return self.tell(why, cx),
        };
        if !command.is_empty() {
            self.change(
                |listing| {
                    listing.set(&name, &command, None);
                    // Its command is kept for when it is turned on.
                    if off {
                        listing.turn_off(&name);
                    }
                },
                cx,
            );
        } else if !shown.of_cox {
            self.tell("Give the program the server runs.", cx);
        } else if shown.command.is_some() {
            self.change(|listing| listing.unset_command(&name), cx);
        }
    }

    /// Takes the server shown, one of the human's, out of their
    /// `servers.json`.
    fn remove(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.shown().map(|shown| shown.server.name.clone()) else {
            return;
        };
        self.command.update(cx, |input, cx| input.set_text("", cx));
        self.change(|listing| listing.forget(&name), cx);
    }

    /// What the section shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let mut lines = self.registry.described(&self.items(), cx);
        if self.shown().is_some() {
            let mut line = format!("Server override: {:?}", self.text(cx));
            if self.changed(cx) {
                line.push_str(" (not kept)");
            }
            lines.push(line);
        }
        if let Some(told) = &self.told {
            lines.push(format!("Server told: {told}"));
        }
        if let Some(why) = &self.unreadable {
            lines.push(format!("servers.json cannot be read: {why}"));
        }
        if let Some(why) = &self.failed {
            lines.push(format!("Servers: {why}"));
        }
        lines
    }

    /// The list of the servers, for the middle of the screen.
    pub fn list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.registry.list(&self.items(), window, cx)
    }

    /// What `Override` holds of `shown`, the server shown, while it is
    /// unfolded.
    fn render_override(
        &self,
        shown: &Shown,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focused = self.command.focus_handle(cx).is_focused(window);
        let command =
            form::framed(&self.command, focused).debug_selector(|| "server-command".to_owned());
        let managed = shown
            .command
            .is_none()
            .then(|| self.registry.managed(&shown.server.name, cx))
            .flatten();
        let remove = (!shown.of_cox).then(|| {
            form::under(
                registry::small("server-remove".into(), "Remove", Kind::Quiet)
                    .on_hint_click(cx.listener(|section, _, _, cx| section.remove(cx))),
            )
            .flex()
        });
        let told = self
            .told
            .as_ref()
            .map(|told| form::under(words.note(told, FAILED)));
        form::rows()
            .child(form::row("Command", command))
            .children(managed)
            .children(remove)
            .children(told)
    }
}

impl Registered for ServersSection {
    fn registry(&mut self) -> &mut Registry {
        &mut self.registry
    }

    fn show(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        if selection == Selection::Custom {
            window.focus(&self.custom[0].focus_handle(cx));
        }
        self.registry.select(selection);
        self.told = None;
        self.fill(cx);
        cx.notify();
    }

    fn switch(&mut self, key: &str, on: bool, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        self.change(
            |listing| {
                if on {
                    listing.turn_on(key);
                } else {
                    listing.turn_off(key);
                }
            },
            cx,
        );
    }

    fn choose(&mut self, key: &str, choice: Choice, cx: &mut Context<Self>) {
        let chosen = binaries::choose(binaries::Kind::Server, key, Some(&choice));
        self.failed = chosen.err().map(|error| {
            tracing::error!("the program that runs the server {key} is not kept: {error:#}");
            format!("Cox cannot keep it: {error:#}")
        });
        self.look_at(false, cx);
        cx.notify();
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        self.look_at(true, cx);
    }

    fn install(&mut self, key: &str, cx: &mut Context<Self>) {
        let server = self.servers.iter().find(|shown| shown.server.name == key);
        let Some(server) = server.map(|shown| shown.server.clone()) else {
            return;
        };
        self.registry
            .install(key, move |_| servers::install(&server), cx);
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let [name, languages, command] = self.custom_texts(cx);
        let command = match line::split(&command) {
            Ok(command) if !command.is_empty() => command,
            Ok(_) => return self.tell("Give the program the server runs.", cx),
            Err(why) => return self.tell(why, cx),
        };
        let languages: Vec<String> = languages
            .split([',', ' '])
            .filter(|language| !language.is_empty())
            .map(str::to_owned)
            .collect();
        if name.is_empty() {
            return self.tell("Name the server.", cx);
        }
        if languages.is_empty() {
            return self.tell("Give the languages it knows.", cx);
        }
        if self.servers.iter().any(|shown| shown.server.name == name) {
            return self.tell(format!("A server is named {name} already."), cx);
        }
        self.keep_typed(cx);
        self.registry.select(Selection::Item(name.clone()));
        self.command.update(cx, |input, cx| input.set_text("", cx));
        if self.change(|listing| listing.set(&name, &command, Some(&languages)), cx) {
            for input in &self.custom {
                input.update(cx, |input, cx| input.set_text("", cx));
            }
        } else {
            self.registry.select(Selection::Custom);
        }
    }
}

impl Render for ServersSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        // The words are numbered as they are written, so the lines over
        // the detail go first.
        let unreadable = self.unreadable.as_ref().map(|why| {
            words.note(
                &format!("servers.json cannot be read, so it is left as it is: {why}"),
                FAILED,
            )
        });
        let failed = self.failed.as_ref().map(|why| words.note(why, FAILED));
        let items = self.items();
        let detail = div().flex().flex_col().gap(px(22.));
        let detail =
            if let (Some(item), Some(shown)) = (self.registry.selected(&items), self.shown()) {
                let head = Registry::head(item, &mut words);
                let settings = self.registry.settings(item, &mut words, None, cx);
                let programs = self.registry.programs(&item.key, "BINARY", &mut words, cx);
                let set = shown.command.is_some();
                let fold = self.registry.fold(set, cx);
                let over = self
                    .registry
                    .overriding()
                    .then(|| self.render_override(shown, &mut words, window, cx));
                detail
                    .child(head)
                    .child(settings)
                    .child(programs)
                    .child(registry::section().child(fold).children(over))
            } else {
                let fields = [
                    ("Name", "servers-custom-name", &self.custom[0]),
                    ("Languages", "servers-custom-languages", &self.custom[1]),
                    ("Command", "servers-custom-command", &self.custom[2]),
                ];
                let told = self.told.as_deref();
                detail.child(
                    self.registry
                        .custom("Custom", &fields, told, &mut words, window, cx),
                )
            };
        form::rows()
            .children(unreadable)
            .children(failed)
            .child(detail)
    }
}
