//! The other machines whose Cox may run chats for this one, on the
//! settings screen: those `machines` of `settings.json` lists (see
//! [`coxd::settings::Machine`]), as a list and the detail of the one
//! chosen there (see [`registry`](super::registry)). A machine is not
//! turned on or off, and no program of this machine runs it, so the list
//! is plain, and the detail has no `BINARY`.
//!
//! `Add machine…`, at the head of the list, shows the fields of a new
//! one in place of the detail: its name, and what `ssh` reaches it as,
//! which is its name unless given. Its name stays as it was added, for
//! the chats it runs and the branches fetched from it are told by it, so
//! the detail has it as its title, with `Remove` beside it.
//!
//! Under the title are what `ssh` reaches the machine as and the
//! permission mode the agents of its chats run in, and, folded away under
//! `Override`, where Cox's program and its data folder are there. Each is
//! an input that Enter keeps, as the keyboard leaving it does, and that
//! shows faintly what holds while it is empty. Emptied, its key goes from
//! the machine's entry.
//!
//! The file stays what Cox goes by: what the section keeps it writes to
//! it at once (see [`coxd::settings::set_machine`]), leaving the rest of
//! the list as it was, and it reads it again as it changes. coxd reads
//! the list each time it reaches a machine, so a change holds without Cox
//! starting again. What would have Cox leave the machine out is not
//! written, and a line under its input says why.

use std::fmt::Write as _;

use gpui::{
    AnyElement, App, Context, Div, Entity, Focusable as _, Subscription, Window, div, prelude::*,
    px,
};

use super::form;
use super::registry::{self, Item, Registered, Registry, Selection, Switch};
use super::words::{Part, Words};
use crate::ui::controls::button::Kind;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use coxd::reading::theme::{ASKING, FAILED, FAINT};
use coxd::settings::{Machine, MachineKey, MachineList, Unchanged};

/// What the input of the permission mode shows while it is empty.
const OWN: &str = "agent's own";

/// What the row of `key` is called.
const fn label(key: MachineKey) -> &'static str {
    match key {
        MachineKey::Ssh => "SSH host",
        MachineKey::Permissions => "Permissions",
        MachineKey::Cox => "Cox",
        MachineKey::Data => "Data",
    }
}

/// The input of one key of the machine shown.
struct Field {
    key: MachineKey,
    input: Entity<LineInput>,
    /// What it holds when nothing in it waits to be kept.
    saved: String,
}

impl Field {
    /// What the input holds.
    fn text(&self, cx: &App) -> String {
        self.input.read(cx).text().trim().to_owned()
    }

    /// Whether the input holds what is not kept.
    fn changed(&self, cx: &App) -> bool {
        self.text(cx) != self.saved
    }
}

/// Why what the human last asked for is not kept.
struct Told {
    /// The key whose input it is said under, or none for what is said
    /// of the machine, or of the one to add.
    under: Option<MachineKey>,
    why: String,
}

/// How many entries of `machines` are no machine, as the line over the
/// detail says it, when some are.
fn left_out(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 entry of \"machines\" is not a machine.".to_owned()),
        count => Some(format!("{count} entries of \"machines\" are not machines.")),
    }
}

/// The other machines, as a list and the detail of one.
pub struct MachinesSection {
    registry: Registry,
    /// The machines as `settings.json` lists them now.
    list: MachineList,
    /// The inputs of the machine shown, in the order the detail has them.
    fields: [Field; 4],
    /// The machine the inputs were last filled for.
    filled: Option<String>,
    /// The name of the machine to add, and what `ssh` reaches it as.
    adding: [Entity<LineInput>; 2],
    told: Option<Told>,
    words: Words,
    _subscriptions: Vec<Subscription>,
}

impl MachinesSection {
    /// The section, with the machines as `settings.json` lists them now,
    /// writing what it says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let fields = MachineKey::ALL.map(|key| Field {
            key,
            input: cx.new(LineInput::new),
            saved: String::new(),
        });
        let adding = ["sub", "user@host"].map(|like| {
            cx.new(|cx| {
                let mut input = LineInput::new(cx);
                input.set_placeholder(like, cx);
                input
            })
        });
        let mut subscriptions = Vec::new();
        for field in &fields {
            let key = field.key;
            subscriptions.extend([
                cx.subscribe(&field.input, move |section, _, Submitted, cx| {
                    section.save(key, cx);
                }),
                cx.subscribe(&field.input, move |section, _, Blurred, cx| {
                    section.keep_typed(key, cx);
                }),
            ]);
        }
        for input in &adding {
            subscriptions.push(cx.subscribe(input, |section, _, Submitted, cx| section.add(cx)));
        }
        let mut section = Self {
            registry: Registry::new("machines", "Machine", cx)
                .plain("MACHINES")
                .adding("Add machine…"),
            list: MachineList::default(),
            fields,
            filled: None,
            adding,
            told: None,
            words,
            _subscriptions: subscriptions,
        };
        section.reread(cx);
        section
    }

    /// Reads `settings.json` again, as it changed, showing the machines
    /// as it lists them now; an input changed and not kept stays as the
    /// human left it.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.list = coxd::settings::machine_list();
        self.fill(false, cx);
        cx.notify();
    }

    /// Keeps what the inputs hold that is not kept, as when the screen
    /// closes, and adds the machine whose name the human typed.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.keep_all(cx);
        if !self.adding[0].read(cx).text().trim().is_empty() {
            self.add(cx);
        }
    }

    /// The machines as the list shows them.
    fn items(&self) -> Vec<Item> {
        let items = self.list.machines.iter().map(|machine| Item {
            key: machine.name.clone(),
            name: machine.name.clone(),
            sub: machine.ssh.clone(),
            tags: Vec::new(),
            switch: Switch::On,
        });
        items.collect()
    }

    /// The machine the detail shows, unless it shows the fields of a new
    /// one, or there is none.
    fn shown(&self) -> Option<&Machine> {
        let items = self.items();
        let name = &self.registry.selected(&items)?.key;
        (self.list.machines.iter()).find(|machine| machine.name == *name)
    }

    /// Shows in the inputs what the entry of the machine shown gives,
    /// and faintly what holds where it gives nothing: in every input when
    /// `anew`, or when another machine is shown than they were filled
    /// for, or else in those that hold nothing that waits to be kept.
    fn fill(&mut self, anew: bool, cx: &mut Context<Self>) {
        let shown = self.shown().cloned();
        let name = shown.as_ref().map(|machine| machine.name.clone());
        let anew = anew || self.filled != name;
        for field in &mut self.fields {
            if !anew && field.changed(cx) {
                continue;
            }
            let given = shown.as_ref().and_then(|machine| field.key.given(machine));
            let kept = given.map_or_default(str::to_owned);
            let like = name
                .as_deref()
                .map_or_default(|name| field.key.default_of(name).unwrap_or(OWN).to_owned());
            field.input.update(cx, |input, cx| {
                input.set_text(&kept, cx);
                input.set_placeholder(&like, cx);
            });
            field.saved = kept;
        }
        self.filled = name;
    }

    /// Says `why` the settings stay as they were, under the input of
    /// `under`, or of the machine with none.
    fn tell(&mut self, under: Option<MachineKey>, why: &Unchanged, cx: &mut Context<Self>) {
        if let Unchanged::NotKept(error) = why {
            tracing::error!("the machines are not kept: {error:#}");
        }
        self.told = Some(Told {
            under,
            why: why.to_string(),
        });
        cx.notify();
    }

    /// Keeps what the input of `key` holds, when it is not kept, as when
    /// the keyboard leaves it.
    fn keep_typed(&mut self, key: MachineKey, cx: &mut Context<Self>) {
        if self
            .fields
            .iter()
            .any(|field| field.key == key && field.changed(cx))
        {
            self.save(key, cx);
        }
    }

    /// Keeps what every input holds that is not kept.
    fn keep_all(&mut self, cx: &mut Context<Self>) {
        for key in MachineKey::ALL {
            self.keep_typed(key, cx);
        }
    }

    /// Keeps what the input of `key` holds as that key of the machine
    /// shown; emptied, the key goes from its entry.
    fn save(&mut self, key: MachineKey, cx: &mut Context<Self>) {
        let Some(name) = self.shown().map(|machine| machine.name.clone()) else {
            return;
        };
        let Some(at) = self.fields.iter().position(|field| field.key == key) else {
            return;
        };
        let text = self.fields[at].text(cx);
        if let Err(why) = coxd::settings::set_machine(&name, key, Some(&text)) {
            return self.tell(Some(key), &why, cx);
        }
        if self
            .told
            .as_ref()
            .is_some_and(|told| told.under == Some(key))
        {
            self.told = None;
        }
        // The input shows what the entry gives from now on, which is
        // nothing where what was typed holds without it.
        self.fields[at].saved = text;
        self.reread(cx);
    }

    /// Takes the machine shown out of `settings.json`.
    fn remove(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.shown().map(|machine| machine.name.clone()) else {
            return;
        };
        if let Err(why) = coxd::settings::remove_machine(&name) {
            return self.tell(None, &why, cx);
        }
        self.told = None;
        self.reread(cx);
    }

    /// Empties the fields of the machine to add.
    fn empty_adding(&self, cx: &mut Context<Self>) {
        for input in &self.adding {
            input.update(cx, |input, cx| input.set_text("", cx));
        }
    }

    /// What the section shows, a line each, for `cox --inspect state`:
    /// every machine with what its entry gives, the one the detail shows,
    /// and what the section tells the human.
    #[must_use]
    pub fn described(&self) -> Vec<String> {
        let mut lines: Vec<String> = (self.list.machines.iter())
            .map(|machine| {
                let mut line = format!("Machine {:?}: ssh {}", machine.name, machine.ssh);
                for key in [MachineKey::Permissions, MachineKey::Cox, MachineKey::Data] {
                    if let Some(given) = key.given(machine) {
                        let _ = write!(line, ", {} {given}", key.key());
                    }
                }
                line
            })
            .collect();
        match self.registry.selection(&self.items()) {
            Some(Selection::Custom) => lines.push("Machine shown: Add".to_owned()),
            Some(Selection::Item(name)) => lines.push(format!("Machine shown: {name:?}")),
            None => {}
        }
        if let Some(line) = left_out(self.list.left_out) {
            lines.push(format!("Machines: {line}"));
        }
        if let Some(told) = &self.told {
            lines.push(format!("Machine told: {}", told.why));
        }
        lines
    }

    /// The list of the machines, for the middle of the screen.
    pub fn list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.registry.list(&self.items(), window, cx)
    }

    /// What is told under the input of `under`, or of the machine with
    /// none, when something is.
    fn told(&self, under: Option<MachineKey>, words: &mut Part) -> Option<Div> {
        let told = self.told.as_ref().filter(|told| told.under == under)?;
        Some(words.note(&told.why, FAILED))
    }

    /// The rows of `keys`, each its input, with what is told under it.
    fn render_rows(
        &self,
        keys: [MachineKey; 2],
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut rows = form::rows();
        for field in self.fields.iter().filter(|field| keys.contains(&field.key)) {
            let key = field.key;
            let focused = field.input.focus_handle(cx).is_focused(window);
            let input = form::framed(&field.input, focused)
                .debug_selector(move || format!("machine-{}", key.key()));
            rows = rows
                .child(form::row(label(key), input))
                .children(self.told(Some(key), words).map(form::under));
        }
        rows
    }

    /// The detail of `machine`, the one shown.
    fn render_machine(
        &self,
        machine: &Machine,
        words: &mut Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let remove = registry::small("machine-remove".into(), "Remove", Kind::Quiet)
            .on_hint_click(cx.listener(|section, _, _, cx| section.remove(cx)));
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(words.title(&machine.name)))
            .child(remove);
        let told = self.told(None, words);
        let reached = [MachineKey::Ssh, MachineKey::Permissions];
        let rows = self.render_rows(reached, words, window, cx);
        let there = [MachineKey::Cox, MachineKey::Data];
        let set = there.iter().any(|key| key.given(machine).is_some());
        let fold = self.registry.fold(set, cx);
        let over = self
            .registry
            .overriding()
            .then(|| self.render_rows(there, words, window, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(registry::section().child(head).children(told))
            .child(rows)
            .child(registry::section().child(fold).children(over))
    }
}

impl Registered for MachinesSection {
    fn registry(&mut self) -> &mut Registry {
        &mut self.registry
    }

    fn show(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_all(cx);
        if selection == Selection::Custom {
            window.focus(&self.adding[0].focus_handle(cx));
        } else {
            // `Cancel` leaves nothing for the closing screen to add.
            self.empty_adding(cx);
        }
        self.registry.select(selection);
        self.told = None;
        self.fill(true, cx);
        cx.notify();
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let [name, ssh] = self
            .adding
            .each_ref()
            .map(|input| input.read(cx).text().trim().to_owned());
        if let Err(why) = coxd::settings::add_machine(&name, Some(&ssh)) {
            return self.tell(None, &why, cx);
        }
        self.empty_adding(cx);
        self.registry.select(Selection::Item(name));
        self.told = None;
        self.reread(cx);
    }
}

impl Render for MachinesSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        // The words are numbered as they are written, so the line over
        // the detail goes first.
        let left_out = left_out(self.list.left_out).map(|line| {
            words
                .note(&line, ASKING)
                .debug_selector(|| "machines-left-out".to_owned())
        });
        let items = self.items();
        let detail = match (self.registry.selection(&items), self.shown()) {
            (Some(Selection::Custom), _) => {
                let fields = [
                    ("Name", "machines-add-name", &self.adding[0]),
                    ("SSH host", "machines-add-ssh", &self.adding[1]),
                ];
                let told = self.told.as_ref().map(|told| told.why.as_str());
                self.registry
                    .custom("Add machine", &fields, told, &mut words, window, cx)
            }
            (_, Some(machine)) => self.render_machine(machine, &mut words, window, cx),
            _ => registry::section()
                .debug_selector(|| "machines-none".to_owned())
                .child(words.title("Machines"))
                .child(words.note("None yet", FAINT)),
        };
        form::rows().children(left_out).child(detail)
    }
}
