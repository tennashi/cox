//! The Phone pane of the settings screen: whether coxd serves the page a
//! phone follows the chats on, which is off until the human turns it on
//! here, and, while it is on, how many phones are paired and the code a
//! phone pairs with, so that the human pairs one without a terminal: a
//! phone scans the code, which opens the link that pairs it (see
//! [`coxd::daemon::phone::pairing`]). The code holds the secret, so it
//! shows only once the human asks for it, and goes as they hide it, or
//! as the screen closes.
//!
//! The switch keeps the choice in `settings.json` (see
//! [`coxd::daemon::phone::keep_on`]) and has coxd make the page as it
//! says (see [`coxd::daemon::wire::ToDaemon::PhoneChanged`]): the pane
//! says what coxd answers only when it could not. Under Override are
//! the port the page is served on, and whether the tailnet hands it
//! out, as `phone` holds them (see [`coxd::daemon::phone::keep_how`]),
//! which coxd makes the page by as they change.
//!
//! A phone lost, or a code seen by someone else, the human unpairs every
//! phone: coxd makes the secret again, and lets in no phone paired with
//! the one before (see [`coxd::daemon::wire::ToDaemon::UnpairPhones`]).
//! The code, if it showed, shows again, with the new secret.

use gpui::{
    Bounds, ClipboardItem, Context, Div, Entity, EventEmitter, Focusable as _, FontWeight,
    Subscription, Window, canvas, div, fill, point, prelude::*, px, rgb, size,
};
use qrcodegen::{QrCode, QrCodeEcc};
use serde_json::Value;

use super::form::{self, Tone};
use super::words::{Part, Words};
use crate::ui::controls::button::{Kind, button};
use crate::ui::controls::switch::switch;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::vim::hints::Hinted as _;
use coxd::daemon::phone::{PORT, Pairing, Said, keep_how, keep_on, paired, pairing, said};
use coxd::reading::theme::{ASKING, BORDER, CODE, FAILED, FAINT, PANE};

/// How wide the code is drawn, its quiet edge too.
const CODE_SIZE: f32 = 184.;

/// How many modules of quiet edge the code has around it, as readers
/// want.
const QUIET: i32 = 4;

/// What the section shows.
enum Shown {
    /// The button that shows the code.
    Hidden,
    /// Tailscale is asked where the page is.
    Finding,
    /// The code, with where the page is.
    Code { pairing: Pairing, code: QrCode },
    /// Why there is no code.
    Failed(String),
    /// Every phone is being unpaired, the code to show again after, with
    /// the new secret, if `show`.
    Unpairing { show: bool },
}

/// The human asked to unpair every phone.
pub struct UnpairPhones;

/// `phone` in `settings.json` changed: coxd is to make the page as it
/// says now.
pub struct PhoneChanged;

/// What became of the page as the switch was last turned.
enum Made {
    /// The switch was not turned since the screen opened.
    Unasked,
    /// coxd makes the page as the settings say.
    Making,
    /// coxd made it: the ports of the tailnet that `tailscale serve`
    /// hands to the page no more.
    Done { unserved: Vec<u16> },
    /// The choice could not be kept, or coxd could not make the page as
    /// the settings say: why.
    Failed(String),
}

/// The phone, to turn on and to pair.
pub struct PhoneSection {
    /// What `settings.json` says of the page, or why it cannot be read.
    said: Result<Said, String>,
    made: Made,
    shown: Shown,
    /// Whether the link was copied, since the code showed.
    copied: bool,
    /// Whether every phone was unpaired, since the screen opened.
    unpaired: bool,
    /// How many phones are paired, as coxd kept them when the section
    /// last looked.
    paired: usize,
    /// The port the page is served on, to type another.
    port: Entity<LineInput>,
    /// Why how the page is served could not be kept, if it could not.
    how_failed: Option<String>,
    /// Whether what is under Override shows.
    overriding: bool,
    words: Words,
    _subscriptions: [Subscription; 2],
}

impl PhoneSection {
    /// The section, with the code hidden, writing what it says in
    /// `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let port = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder(PORT.to_string(), cx);
            input.set_text(&port_kept(), cx);
            input
        });
        let subscriptions = [
            cx.subscribe(&port, |section, _, Submitted, cx| section.keep_port(cx)),
            cx.subscribe(&port, |section, _, Blurred, cx| section.keep_typed(cx)),
        ];
        Self {
            said: said(),
            made: Made::Unasked,
            shown: Shown::Hidden,
            copied: false,
            unpaired: false,
            paired: paired(),
            port,
            how_failed: None,
            overriding: false,
            words,
            _subscriptions: subscriptions,
        }
    }

    /// Whether the settings turn the page on.
    #[must_use]
    pub fn on(&self) -> bool {
        self.said.as_ref().is_ok_and(|said| said.on)
    }

    /// Keeps the port typed, when it is not the one kept, as when the
    /// keyboard leaves its input, or the screen closes.
    pub fn keep_typed(&mut self, cx: &mut Context<Self>) {
        if self.port.read(cx).text().trim() != port_kept() {
            self.keep_port(cx);
        }
    }

    /// Keeps the port the input names, or, emptied, none, so that the
    /// page is served on Cox's own.
    fn keep_port(&mut self, cx: &mut Context<Self>) {
        let text = self.port.read(cx).text().trim().to_owned();
        let port = if text.is_empty() {
            None
        } else {
            match text.parse::<u16>() {
                Ok(port) if port > 0 => Some(Value::from(port)),
                _ => {
                    self.how_failed = Some("A port is a number from 1 to 65535.".to_owned());
                    return cx.notify();
                }
            }
        };
        self.keep_how("port", port, cx);
    }

    /// Keeps `value` as `key` of how the page is served, and has coxd
    /// make the page so, when it is on.
    fn keep_how(&mut self, key: &str, value: Option<Value>, cx: &mut Context<Self>) {
        if let Err(error) = keep_how(key, value) {
            tracing::error!("how the phone's page is served is not kept: {error:#}");
            self.how_failed = Some(format!("Cox cannot keep it: {error:#}"));
            return cx.notify();
        }
        self.how_failed = None;
        let before = self.said.clone();
        self.said = said();
        if self.on() && self.said != before && !matches!(self.made, Made::Making) {
            self.asked(cx);
        }
        cx.notify();
    }

    /// Shows what `settings.json` says now, and has coxd make the page so
    /// when another program turned it on or off there.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        let before = self.on();
        self.said = said();
        self.paired = paired();
        let port = port_kept();
        if self.port.read(cx).text() != port {
            self.port.update(cx, |input, cx| input.set_text(&port, cx));
        }
        if self.on() != before && !matches!(self.made, Made::Making) {
            self.asked(cx);
        }
        cx.notify();
    }

    /// Keeps `on`, and has coxd turn the page on or off with it.
    fn choose(&mut self, on: bool, cx: &mut Context<Self>) {
        if matches!(self.made, Made::Making) || (on == self.on() && self.said.is_ok()) {
            return;
        }
        if let Err(error) = keep_on(on) {
            tracing::error!("the phone's page is not kept on or off: {error:#}");
            self.made = Made::Failed(format!("Cox cannot keep it: {error:#}"));
            cx.notify();
            return;
        }
        self.said = said();
        self.asked(cx);
    }

    /// Has coxd make the page as the settings say now.
    fn asked(&mut self, cx: &mut Context<Self>) {
        self.made = Made::Making;
        self.shown = Shown::Hidden;
        self.copied = false;
        cx.emit(PhoneChanged);
        cx.notify();
    }

    /// coxd made the page as the settings say: served, `on`, or not,
    /// with the ports of the tailnet that hand it out no more,
    /// `unserved`, unless `failed` says why it is not as they say.
    pub fn made(
        &mut self,
        on: bool,
        unserved: Vec<u16>,
        failed: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.made, Made::Making) {
            return;
        }
        self.made = match failed {
            Some(why) if self.on() && !on => {
                Made::Failed(format!("coxd does not serve the page: {why}"))
            }
            Some(why) => Made::Failed(why),
            None => Made::Done { unserved },
        };
        cx.notify();
    }

    /// Why the page is not as the switch says, if it is not.
    fn failed(&self) -> Option<String> {
        match (&self.said, &self.made) {
            (Err(why), _) => Some(format!("The page is off: {why}.")),
            (Ok(_), Made::Failed(why)) => Some(why.clone()),
            (Ok(_), _) => None,
        }
    }

    /// What the section shows, for `cox --inspect state`: never the
    /// secret.
    #[must_use]
    pub fn described(&self) -> String {
        let made = match &self.made {
            Made::Unasked => String::new(),
            Made::Making => "; coxd makes the page so".to_owned(),
            Made::Done { unserved } if unserved.is_empty() => "; coxd made the page so".to_owned(),
            Made::Done { unserved } => {
                format!("; coxd made the page so, and the tailnet no longer serves {unserved:?}")
            }
            Made::Failed(why) => format!("; failed — {why}"),
        };
        match &self.said {
            Err(why) => return format!("Phone: off — {why}"),
            Ok(said) if !said.on => return format!("Phone: off{made}"),
            Ok(_) => {}
        }
        let shown = match &self.shown {
            Shown::Hidden => "Phone: the pairing code hidden".to_owned(),
            Shown::Finding => "Phone: asking Tailscale where the page is".to_owned(),
            Shown::Code { pairing, .. } => {
                format!("Phone: the pairing code shown, for {}", pairing.page)
            }
            Shown::Failed(why) => format!("Phone: no pairing code — {why}"),
            Shown::Unpairing { .. } => "Phone: unpairing every phone".to_owned(),
        };
        let shown = shown.replacen("Phone:", "Phone: on,", 1) + &made;
        if self.unpaired {
            shown + "; every phone unpaired"
        } else {
            shown
        }
    }

    /// Asks Tailscale where the page is, apart from the window, which it
    /// may take seconds to answer, and shows the code once it does.
    fn show(&mut self, cx: &mut Context<Self>) {
        if matches!(self.shown, Shown::Finding | Shown::Unpairing { .. }) {
            return;
        }
        self.shown = Shown::Finding;
        self.copied = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let found = cx.background_spawn(async move { pairing() }).await;
            this.update(cx, |section, cx| {
                // Hidden meanwhile, it stays hidden.
                if !matches!(section.shown, Shown::Finding) {
                    return;
                }
                section.paired = paired();
                section.shown = match found {
                    Ok(pairing) => match QrCode::encode_text(&pairing.pair, QrCodeEcc::Medium) {
                        Ok(code) => Shown::Code { pairing, code },
                        Err(error) => Shown::Failed(format!("Cox cannot make the code: {error}")),
                    },
                    Err(error) => Shown::Failed(format!("{error:#}")),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// What the section says beside the code `pairing` is drawn as:
    /// where the page is, and what the human has to do for a phone to
    /// reach it.
    fn told(&self, pairing: &Pairing, words: &mut Part, cx: &mut Context<Self>) -> Div {
        let page = div()
            .flex()
            .gap_3()
            .text_size(px(12.))
            .child(div().text_color(rgb(FAINT)).child("Page"))
            .child(
                div()
                    .min_w_0()
                    .text_color(rgb(CODE))
                    .child(pairing.page.clone()),
            );
        let asks = if pairing.login.is_none() {
            Some("Tailscale does not name this Mac: the code opens the page on this Mac alone.")
        } else if pairing.magic_dns {
            None
        } else {
            Some("Turn MagicDNS on in the tailnet for the phone to find this Mac.")
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(page)
            .children(asks.map(|asks| words.note(asks, ASKING)))
            .child(
                div().flex().child(
                    button(
                        "copy-pairing",
                        if self.copied { "Copied" } else { "Copy link" },
                        Kind::Plain,
                    )
                    .on_hint_click(cx.listener(|section, _, _, cx| section.copy(cx))),
                ),
            )
    }

    /// Asks coxd to unpair every phone, showing the code again after, if
    /// it shows now.
    fn unpair(&mut self, cx: &mut Context<Self>) {
        if matches!(self.shown, Shown::Finding | Shown::Unpairing { .. }) {
            return;
        }
        let show = matches!(self.shown, Shown::Code { .. });
        self.shown = Shown::Unpairing { show };
        self.copied = false;
        cx.emit(UnpairPhones);
        cx.notify();
    }

    /// Every phone is unpaired, unless `failed` says why not.
    pub fn unpaired(&mut self, failed: Option<String>, cx: &mut Context<Self>) {
        let Shown::Unpairing { show } = self.shown else {
            return;
        };
        if let Some(why) = failed {
            self.shown = Shown::Failed(format!("The phones are still paired: {why}"));
            cx.notify();
            return;
        }
        self.unpaired = true;
        self.paired = paired();
        self.shown = Shown::Hidden;
        if show {
            self.show(cx);
        }
        cx.notify();
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        self.shown = Shown::Hidden;
        self.copied = false;
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Shown::Code { pairing, .. } = &self.shown {
            cx.write_to_clipboard(ClipboardItem::new_string(pairing.pair.clone()));
            self.copied = true;
            cx.notify();
        }
    }
}

/// What `settings.json` holds as the port the page is served on, as its
/// input shows it: nothing when it names none.
fn port_kept() -> String {
    coxd::settings::kept_within("phone", "port").map_or_default(|port| port.to_string())
}

impl EventEmitter<UnpairPhones> for PhoneSection {}
impl EventEmitter<PhoneChanged> for PhoneSection {}

/// The code `code`, dark on light, as readers read it best, with its
/// quiet edge, `CODE_SIZE` wide.
#[expect(
    clippy::cast_precision_loss,
    reason = "a code is at most 177 modules across"
)]
fn drawn(code: &QrCode) -> impl IntoElement + use<> {
    let modules = code.size();
    let dark: Vec<(i32, i32)> = (0..modules)
        .flat_map(|y| (0..modules).map(move |x| (x, y)))
        .filter(|&(x, y)| code.get_module(x, y))
        .collect();
    let across = modules + 2 * QUIET;
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            window.paint_quad(fill(bounds, rgb(0xff_ffff)));
            let module = bounds.size.width / across as f32;
            for &(x, y) in &dark {
                let at = point(
                    bounds.origin.x + module * (x + QUIET) as f32,
                    bounds.origin.y + module * (y + QUIET) as f32,
                );
                window.paint_quad(fill(Bounds::new(at, size(module, module)), rgb(0)));
            }
        },
    )
    .flex_shrink_0()
    .size(px(CODE_SIZE))
}

impl PhoneSection {
    /// The box the phones are paired in: how many are, the button that
    /// shows the code or hides it, and the code while it shows.
    fn render_pairing(&self, words: &mut Part, cx: &mut Context<Self>) -> Div {
        let count = form::pill(
            if self.paired > 0 {
                Tone::Well
            } else {
                Tone::Plain
            },
            format!("{} paired", self.paired),
        )
        .debug_selector(|| "phones-paired".to_owned());
        let toggle = match &self.shown {
            Shown::Hidden | Shown::Failed(_) => Some(
                button("show-pairing", "Show code", Kind::Plain)
                    .on_hint_click(cx.listener(|section, _, _, cx| section.show(cx))),
            ),
            Shown::Code { .. } => Some(
                button("hide-pairing", "Hide", Kind::Plain)
                    .on_hint_click(cx.listener(|section, _, _, cx| section.hide(cx))),
            ),
            Shown::Finding | Shown::Unpairing { .. } => None,
        };
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Pairing"),
            )
            .child(count)
            .child(div().flex_1())
            .children(toggle);
        let body = match &self.shown {
            Shown::Hidden => None,
            Shown::Finding => Some(words.note("Finding the page…", FAINT)),
            Shown::Unpairing { .. } => Some(words.note("Unpairing…", FAINT)),
            Shown::Failed(why) => Some(words.note(why, FAILED)),
            Shown::Code { pairing, code } => Some(
                div()
                    .flex()
                    .items_start()
                    .gap_4()
                    .child(
                        div()
                            .debug_selector(|| "pairing-code".to_owned())
                            .rounded(px(10.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .child(drawn(code)),
                    )
                    .child(self.told(pairing, words, cx)),
            ),
        };
        div()
            .mt_1()
            .px(px(14.))
            .py_3()
            .flex()
            .flex_col()
            .gap_3()
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANE))
            .child(head)
            .children(body)
    }

    /// What is under Override: whether the tailnet hands the page out,
    /// and the port it is served on.
    fn render_override(&self, words: &mut Part, window: &Window, cx: &mut Context<Self>) -> Div {
        let tailscale = self.said.as_ref().map_or_else(
            |_| coxd::host::storage::installed(),
            |said| said.config.tailscale,
        );
        let focused = self.port.focus_handle(cx).is_focused(window);
        form::rows()
            .child(form::row(
                "Tailscale",
                switch("phone-tailscale", tailscale).on_hint_click(cx.listener(
                    move |section, _, _, cx| {
                        section.keep_how("tailscale", Some(Value::Bool(!tailscale)), cx);
                    },
                )),
            ))
            .child(form::row(
                "Port",
                form::framed(&self.port, focused).debug_selector(|| "phone-port".to_owned()),
            ))
            .children(
                self.how_failed
                    .as_ref()
                    .map(|why| form::under(words.note(why, FAILED))),
            )
    }
}

impl Render for PhoneSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        let on = self.on();
        let switch = switch("phone-switch", on)
            .on_hint_click(cx.listener(move |section, _, _, cx| section.choose(!on, cx)));
        let failed = self.failed().map(|why| {
            form::under(words.note(&why, FAILED)).debug_selector(|| "phone-told".to_owned())
        });
        let pairing = (on && !matches!(self.made, Made::Making)).then(|| {
            form::rows()
                .child(self.render_pairing(&mut words, cx))
                .child(
                    div().flex().child(
                        button("unpair-phones", "Unpair all", Kind::Quiet)
                            .on_hint_click(cx.listener(|section, _, _, cx| section.unpair(cx))),
                    ),
                )
        });
        let overriding = self.overriding;
        let folded = overriding.then(|| self.render_override(&mut words, window, cx));
        form::rows()
            .child(form::row("Phone page", switch))
            .children(failed)
            .children(pairing)
            .child(
                form::fold("phone-override", "Override", overriding).on_hint_click(cx.listener(
                    |section, _, _, cx| {
                        section.overriding = !section.overriding;
                        cx.notify();
                    },
                )),
            )
            .children(folded)
    }
}
