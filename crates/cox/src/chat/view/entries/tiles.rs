//! What the agent showed the human: a picture, a video, a file, or a page
//! of the stage, each on a line of its own in the conversation, and as a
//! tile of the card the human closes the work on.

use cox_core::entry::MediaKind;
use cox_core::theme::{DIM, HOVER, LINK, RAISED};
use coxd::chats::chat::conversation::Entry;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

use crate::chat::view::ChatView;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;

/// How tall a picture shown in the conversation grows.
const MEDIA_HEIGHT: f32 = 360.;
/// The widest a picture in the conversation is drawn, the panel narrowing it
/// further.
const MEDIA_WIDTH: f32 = 480.;

/// How wide a picture of `size` is drawn, as big as fits in
/// `MEDIA_WIDTH` by `MEDIA_HEIGHT`, keeping its shape, so that its height
/// follows from its width with no empty band beside it; one of no known size
/// takes the whole width.
fn media_width(size: Option<(u32, u32)>) -> f32 {
    size.map_or(MEDIA_WIDTH, |size| {
        fitted(size, (MEDIA_WIDTH, MEDIA_HEIGHT))
    })
}

/// How wide a picture of `size`, in pixels, is drawn to fit in `within`,
/// across and down, keeping its shape, and no bigger than it is; one of
/// no size takes the whole width.
#[expect(
    clippy::cast_precision_loss,
    reason = "a picture is far smaller than f32 counts exactly"
)]
pub(super) fn fitted((width, height): (u32, u32), (across, down): (f32, f32)) -> f32 {
    if width == 0 || height == 0 {
        return across;
    }
    let (width, height) = (width as f32, height as f32);
    width.min(down * width / height).min(across)
}

/// A picture shown in the conversation, as big as fits, or a video, on
/// a line of its own, each with its caption, or where it was shown from,
/// under it: a click opens it on the stage, where a video plays.
pub(super) fn render_media(
    index: usize,
    (file, kind, from, caption): (&str, MediaKind, &str, Option<&str>),
    size: Option<(u32, u32)>,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = format!("cox://api/media/{file}");
    let shown = match (kind, coxd::kept::media::kept(file)) {
        (MediaKind::Image, Some((path, _))) => div()
            .max_w_full()
            .child(
                gpui::img(path)
                    .w(px(media_width(size)))
                    .max_w_full()
                    .object_fit(gpui::ObjectFit::Contain)
                    .rounded(px(8.)),
            )
            .into_any_element(),
        _ => div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .bg(rgb(RAISED))
            .text_color(rgb(LINK))
            .child("▶")
            .child(
                div()
                    .min_w_0()
                    .child(ellipsis(SharedString::from(from.to_owned()))),
            )
            .into_any_element(),
    };
    let under = caption.unwrap_or(from).to_owned();
    div()
        .id(("media", index))
        .debug_selector(move || format!("media-{index}"))
        .flex()
        .flex_col()
        .gap_1()
        .cursor_pointer()
        .child(shown)
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(SharedString::from(under)),
        )
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// How big a picture or video shown is drawn on the card the human closes
/// the work on, square.
const THUMBNAIL: f32 = 80.;

/// What the agent showed of the work at `index`, `entry`, as a tile of the
/// card the human closes the work on: a picture, a video, a file, or a
/// page shown at a place (see [`PageShown`]).
pub(super) fn render_tile(
    index: usize,
    entry: &Entry,
    cx: &mut Context<ChatView>,
) -> Option<AnyElement> {
    match entry {
        Entry::Media {
            file, kind, from, ..
        } => Some(render_thumbnail(index, file, *kind, from, cx)),
        Entry::Shown {
            path,
            markdown,
            lines,
            ..
        } => Some(render_shown_tile(index, path, *markdown, *lines, cx)),
        entry => PageShown::of(entry).map(|shown| render_page_tile(index, shown, cx)),
    }
}

/// Where the file the agent showed at `path` opens, at `lines`: as
/// Markdown, or as code at the lines, as a path in the conversation does.
fn shown_link(path: &str, lines: Option<(usize, usize)>) -> String {
    match lines {
        Some((first, last)) if first == last => format!("{path}:{first}"),
        Some((first, last)) => format!("{path}:{first}-{last}"),
        None => path.to_owned(),
    }
}

/// What a file the agent showed is called, with its lines, if it named
/// them, as `main.rs:12-20`.
fn shown_name(path: &str, lines: Option<(usize, usize)>) -> String {
    let name = std::path::Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    match lines {
        Some((first, last)) if first == last => format!("{name}:{first}"),
        Some((first, last)) => format!("{name}:{first}-{last}"),
        None => name,
    }
}

/// A file the agent showed the human on the stage, as a row of the
/// conversation, which a click opens there again.
pub(super) fn render_shown(
    index: usize,
    path: &str,
    markdown: bool,
    lines: Option<(usize, usize)>,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = shown_link(path, lines);
    let at = lines.map(|_| shown_name(path, lines));
    div()
        .id(("shown", index))
        .debug_selector(move || format!("shown-{index}"))
        .flex()
        .items_center()
        .gap_2()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(rgb(RAISED))
        .cursor_pointer()
        .hover(|row| row.bg(rgb(HOVER)))
        .child(
            div()
                .text_color(rgb(LINK))
                .child(if markdown { "≡" } else { "‹›" }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(ellipsis(SharedString::from(path.to_owned()))),
        )
        .children(at.map(|at| {
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(SharedString::from(at))
        }))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// A file the agent showed, as a tile of the card the human closes the
/// work on, beside the pictures, which a click opens on the stage.
fn render_shown_tile(
    index: usize,
    path: &str,
    markdown: bool,
    lines: Option<(usize, usize)>,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = shown_link(path, lines);
    let name = shown_name(path, lines);
    div()
        .id(("shown-tile", index))
        .debug_selector(move || format!("shown-tile-{index}"))
        .size(px(THUMBNAIL))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p_1()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(rgb(RAISED))
        .cursor_pointer()
        .child(
            div()
                .text_size(px(18.))
                .text_color(rgb(LINK))
                .child(if markdown { "≡" } else { "‹›" }),
        )
        .child(
            div()
                .w_full()
                .text_size(px(11.))
                .text_color(rgb(DIM))
                .text_center()
                .child(ellipsis(SharedString::from(name))),
        )
        .tooltip(crate::ui::tip(path.to_owned()))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// What a map the agent showed is called: the map, by its name, unless
/// the project's first, and the node it opened at last, by its id.
fn map_shown_name(map: Option<&str>, at: &[String]) -> (String, Option<String>) {
    let name = map.map_or_else(|| "Map".to_owned(), |map| format!("Map {map}"));
    (name, at.last().cloned())
}

/// A page of the stage the agent showed the human at a place, as the
/// conversation draws it: a map, a trace or a contract.
pub(super) struct PageShown {
    /// What its row and its tile go by, as `map-shown` and `map-tile`.
    row: &'static str,
    tile: &'static str,
    icon: crate::ui::icons::Icon,
    name: String,
    /// Where on it the agent opened it, if anywhere.
    at: Option<String>,
    /// The address that opens it there again.
    link: String,
}

impl PageShown {
    /// What `entry` keeps of a page the agent showed, if it is of one:
    /// the one place that says what each such page goes by.
    pub(super) fn of(entry: &Entry) -> Option<Self> {
        use crate::stage::tabs::links;
        use crate::ui::icons::Icon;
        Some(match entry {
            Entry::MapShown { map, at } => {
                let (name, at_last) = map_shown_name(map.as_deref(), at);
                Self {
                    row: "map-shown",
                    tile: "map-tile",
                    icon: Icon::Map,
                    name,
                    at: at_last,
                    link: links::map_url(map.as_deref(), at),
                }
            }
            Entry::TraceShown { trace, step } => Self {
                row: "trace-shown",
                tile: "trace-tile",
                icon: Icon::Trace,
                name: format!("Trace {trace}"),
                at: step.map(|step| format!("step {step}")),
                link: links::trace_url(trace, *step),
            },
            Entry::ContractShown { contract, at } => Self {
                row: "contract-shown",
                tile: "contract-tile",
                icon: Icon::Contract,
                name: format!("Contract {contract}"),
                at: at.clone(),
                link: links::contract_url(contract, at.as_deref()),
            },
            _ => return None,
        })
    }
}

/// A page the agent showed on the stage, as a row, which a click opens
/// there again, where the agent opened it.
pub(super) fn render_page_shown(
    index: usize,
    shown: PageShown,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let PageShown {
        row,
        icon,
        name,
        at,
        link,
        ..
    } = shown;
    div()
        .id((row, index))
        .debug_selector(move || format!("{row}-{index}"))
        .flex()
        .items_center()
        .gap_2()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(rgb(RAISED))
        .cursor_pointer()
        .hover(|row| row.bg(rgb(HOVER)))
        .child(crate::ui::icons::icon(icon, 14., LINK))
        .child(div().flex_none().child(SharedString::from(name)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .children(at.map(|at| ellipsis(SharedString::from(at)))),
        )
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// A page the agent showed, as a tile of the card the human closes the
/// work on, beside the pictures, which a click opens on the stage.
fn render_page_tile(index: usize, shown: PageShown, cx: &mut Context<ChatView>) -> AnyElement {
    let PageShown {
        tile,
        icon,
        name,
        at,
        link,
        ..
    } = shown;
    let tip = at
        .as_ref()
        .map_or_else(|| name.clone(), |at| format!("{name}: {at}"));
    div()
        .id((tile, index))
        .debug_selector(move || format!("{tile}-{index}"))
        .size(px(THUMBNAIL))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p_1()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(rgb(RAISED))
        .cursor_pointer()
        .child(crate::ui::icons::icon(icon, 18., LINK))
        .child(
            div()
                .w_full()
                .text_size(px(11.))
                .text_color(rgb(DIM))
                .text_center()
                .child(ellipsis(SharedString::from(at.unwrap_or(name)))),
        )
        .tooltip(crate::ui::tip(tip))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// The picture or video `file` the agent showed, at `index`, small and
/// square, for the card the human closes the work on: a click opens it
/// on the stage, as the picture in the conversation does.
fn render_thumbnail(
    index: usize,
    file: &str,
    kind: MediaKind,
    from: &str,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = format!("cox://api/media/{file}");
    let shown = match (kind, coxd::kept::media::kept(file)) {
        (MediaKind::Image, Some((path, _))) => gpui::img(path)
            .size(px(THUMBNAIL))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element(),
        _ => div().text_color(rgb(LINK)).child("▶").into_any_element(),
    };
    div()
        .id(("thumbnail", index))
        .debug_selector(move || format!("thumbnail-{index}"))
        .size(px(THUMBNAIL))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(rgb(RAISED))
        .cursor_pointer()
        .child(shown)
        .tooltip(crate::ui::tip(from.to_owned()))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}
