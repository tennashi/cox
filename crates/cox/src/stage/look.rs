//! What is looked at on the stage from away from the window, as from
//! the human's phone, which coxd asks the window for (see
//! `FromDaemon::Look`): a look names a tab, and is answered what the tab
//! shows, or why nothing of it is shown. The window opens nothing for a
//! look, and shows the human nothing of it. A look at the whole window
//! (see `FromDaemon::LookAtWindow`) is answered a picture of it, as the
//! screen shows it ([`pack_png`]).
//!
//! A tab that tells what it shows as it goes has [`Looks`]. It counts
//! how often what it shows changed, its `seq`, and a look names the
//! `seq` it was last answered with, to be answered once the tab shows
//! something else. One look waits at a time: a newer one takes the place
//! of the one before it, which is answered nothing here. There is at
//! most one answer every [`EVERY`], however fast the tab changes. With
//! no look waiting, a change only counts.
//!
//! A terminal answers its last [`LINES`] lines, as text, and so does a
//! list the tab reads now and then, of the Mac's windows or of the
//! Android devices (see [`Tells`]): what it lists, a line each. A page, a Mac
//! window and an Android device answer a picture (see [`Pictures`]): a
//! copy of the picture the tab has, which stays the window's to draw,
//! scaled down to the width the look asks for and packed as JPEG, away
//! from the window's thread.
//!
//! What was measured on an M-series Mac for a page of 2000 by 2200
//! pixels, 15 runs each: scaled to 780 wide and packed at quality 70,
//! a page of text is 127 KB and a photograph 72 KB; at 1170 wide, 235 KB
//! and 138 KB. The `image` crate packs one in 5 ms at 780 and 10 ms at
//! 1170, `jpeg-encoder` in 3 and 7 ms with the colour halved, and
//! `turbojpeg` in 1 and 2 ms; scaling takes `image` 13 to 18 ms. At four
//! pictures a second at the most, the slowest of them keeps a core
//! busy a tenth of the time, so the crate Cox has already packs them,
//! with the colour whole, which keeps coloured text sharp.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use cox_core::tabs::TabId;
use coxd::daemon::wire::{Looked, Unlooked, View};
use gpui::{Context, Task};
use tokio::sync::oneshot;

use crate::stage::Stage;
use crate::stage::tabs::tab::TabContent;

/// How long a tab waits, at least, between two answers.
pub const EVERY: Duration = Duration::from_millis(250);

/// How well a picture is packed as JPEG, of 100: text of a page scaled
/// to a phone's width reads well at it, and a step lower saves an eighth
/// of the bytes for edges that ring.
const QUALITY: u8 = 70;

/// How many of its last lines a terminal tells.
pub const LINES: usize = 500;

/// Where the answer to a look goes. Dropped unanswered, the look was
/// taken over by a newer one.
pub type Answer = oneshot::Sender<Result<Looked, Unlooked>>;

pub struct Looks {
    seq: u64,
    answered: Option<Instant>,
    waits: Option<Waiting>,
}

/// A look that waits.
struct Waiting {
    /// The `seq` it saw last.
    after: u64,
    /// How wide a picture it asks for at the most, in pixels.
    width: u32,
    answer: Answer,
}

/// A look taken to be answered: the `seq` it is answered with, the one
/// it saw last, how wide a picture it asks for at the most, and where
/// its answer goes.
pub struct Taken {
    pub seq: u64,
    pub after: u64,
    pub width: u32,
    pub answer: Answer,
}

/// When the look that waits is to be answered.
#[derive(Debug, PartialEq, Eq)]
pub enum Due {
    /// Not yet: none waits, or the tab shows what the look saw.
    No,
    /// Once this long passed, as the answer before was less than
    /// [`EVERY`] ago.
    In(Duration),
    Now,
}

impl Looks {
    /// Of a terminal that starts now. Its `seq` counts on from the time,
    /// so that the `seq` of a terminal that had the tab before it, as in
    /// a window that ran earlier, is never this one's: a look that names
    /// one is answered at once.
    #[must_use]
    pub fn starting() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| u64::try_from(since.as_millis()).ok())
            .unwrap_or(1);
        Self::from(now)
    }

    fn from(seq: u64) -> Self {
        Self {
            seq,
            answered: None,
            waits: None,
        }
    }

    /// What the tab shows changed.
    pub fn changed(&mut self) {
        self.seq += 1;
    }

    /// A look that saw the tab at `after` waits from now, in the place
    /// of the one that waited, for a picture `width` pixels wide at the
    /// most, if the tab answers one.
    pub fn look(&mut self, after: u64, width: u32, answer: Answer) {
        self.waits = Some(Waiting {
            after,
            width,
            answer,
        });
    }

    /// When the look that waits is to be answered, at `now`. A look no
    /// one waits for any more is let go.
    pub fn due(&mut self, now: Instant) -> Due {
        let Some(waiting) = &self.waits else {
            return Due::No;
        };
        if waiting.answer.is_closed() {
            self.waits = None;
            return Due::No;
        }
        if waiting.after == self.seq {
            return Due::No;
        }
        let wait = self.answered.map_or(Duration::ZERO, |at| {
            (at + EVERY).saturating_duration_since(now)
        });
        if wait.is_zero() {
            Due::Now
        } else {
            Due::In(wait)
        }
    }

    /// Takes the look that waits, to answer it at `now` with what the
    /// tab shows.
    pub fn take(&mut self, now: Instant) -> Option<Taken> {
        let waiting = self.waits.take()?;
        self.answered = Some(now);
        Some(Taken {
            seq: self.seq,
            after: waiting.after,
            width: waiting.width,
            answer: waiting.answer,
        })
    }

    /// The look `taken` saw what the tab showed as it was taken already:
    /// it waits on from there, unless a newer one took its place.
    pub fn wait_on(&mut self, taken: Taken) {
        if self.waits.is_none() {
            self.waits = Some(Waiting {
                after: taken.seq,
                width: taken.width,
                answer: taken.answer,
            });
        }
    }

    /// Answers the look that waits with `text`, what the terminal shows,
    /// if that is not what it saw, and says how long until it can be
    /// answered, when the answer before was less than [`EVERY`] ago.
    pub fn answer(&mut self, now: Instant, text: impl FnOnce() -> String) -> Option<Duration> {
        match self.due(now) {
            Due::No => return None,
            Due::In(wait) => return Some(wait),
            Due::Now => {}
        }
        let Taken { seq, answer, .. } = self.take(now)?;
        let text = text();
        let lines: Vec<&str> = text.lines().collect();
        let lines = lines[lines.len().saturating_sub(LINES)..]
            .iter()
            .map(|line| (*line).to_owned())
            .collect();
        let looked = Looked {
            seq,
            view: View::Text { lines },
        };
        answer.send(Ok(looked)).ok();
        None
    }

    /// The tab shows nothing now, as a Mac window that closed: the look
    /// that waits is told so.
    pub fn nothing_shown(&mut self) {
        if let Some(waiting) = self.waits.take() {
            waiting.answer.send(Err(Unlooked::NotLive)).ok();
        }
    }
}

impl Drop for Looks {
    /// The tab goes, as it closes: the look that waits is told.
    fn drop(&mut self) {
        if let Some(waiting) = self.waits.take() {
            waiting.answer.send(Err(Unlooked::NoTab)).ok();
        }
    }
}

/// The looks at a tab that answers lines it reads now and then, as a
/// list.
pub struct Tellings {
    looks: Looks,
    /// Answers the look that waits once the tab may answer again.
    later: Option<Task<()>>,
}

impl Tellings {
    #[must_use]
    pub fn starting() -> Self {
        Self {
            looks: Looks::starting(),
            later: None,
        }
    }
}

/// A tab looked at as the lines it reads now and then, as the list of
/// the Mac's windows. The tab reads them as often as it does for the
/// window, whether a look waits or not, and says them as lines only for
/// a look that waits.
pub trait Tells: Sized + 'static {
    fn tellings(&mut self) -> &mut Tellings;

    /// What the tab shows now, a line each, or nothing until it read it
    /// first.
    fn lines_now(&self) -> Option<Vec<String>>;

    /// A look from away from the window, which saw the tab at `after`,
    /// waits from now for it to show something else.
    fn look(&mut self, after: u64, answer: Answer, cx: &mut Context<Self>) {
        self.tellings().looks.look(after, 0, answer);
        self.answer_look(cx);
    }

    /// The tab read something else than it showed.
    fn read_anew(&mut self, cx: &mut Context<Self>) {
        self.tellings().looks.changed();
        self.answer_look(cx);
    }

    /// Answers the look that waits, if the tab shows something else than
    /// it saw: now, or once the tab may answer again.
    fn answer_look(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let tellings = self.tellings();
        tellings.later = None;
        match tellings.looks.due(now) {
            Due::No => return,
            Due::In(wait) => {
                tellings.later = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, Self::answer_look);
                }));
                return;
            }
            Due::Now => {}
        }
        // With nothing read yet, the look waits for the first reading.
        let Some(lines) = self.lines_now() else {
            return;
        };
        self.tellings().looks.answer(now, || lines.join("\n"));
    }
}

/// A picture as a tab has it: its width, its height, and its pixels as
/// BGRA.
pub type Bgra = (u32, u32, Vec<u8>);

/// The looks at a tab that answers a picture, and what answering them
/// keeps.
pub struct Pictures {
    looks: Looks,
    /// The `seq` the last picture was answered with, how wide it was
    /// asked, and what tells it from another (see [`mark`]): a look that
    /// saw that one, and asks it no wider or narrower, is not answered
    /// the same again. A Mac window's mirror hands over pictures while
    /// the window stays as it is, 12 to 31 a second as measured, each of
    /// which counts as a change.
    last: Option<(u64, u32, u64)>,
    /// Whether a picture is being packed for a look: the next waits for
    /// it.
    packing: bool,
    /// Answers the look that waits once the tab may answer again.
    later: Option<Task<()>>,
}

impl Pictures {
    #[must_use]
    pub fn starting() -> Self {
        Self {
            looks: Looks::starting(),
            last: None,
            packing: false,
            later: None,
        }
    }

    /// The tab shows nothing now: the look that waits is told so.
    pub fn nothing_shown(&mut self) {
        self.looks.nothing_shown();
    }
}

/// A tab looked at as a picture.
pub trait Pictured: Sized + 'static {
    fn pictures(&mut self) -> &mut Pictures;

    /// A copy of the picture the tab has now, which stays the window's
    /// to draw, or nothing while it has none.
    fn picture_now(&self) -> Option<Bgra>;

    /// Whether the tab shows what it is of now, as a Mac window's tab
    /// while its window is open.
    fn shows(&self) -> bool {
        true
    }

    /// A look came: what keeps the tab's pictures coming for it, if
    /// they do not come by themselves.
    fn looked_at(&mut self) {}

    /// A look from away from the window, which saw the tab at `after`,
    /// waits from now for it to show something else, for a picture
    /// `width` pixels wide at the most; one at a tab that shows nothing
    /// now is told so at once.
    fn look(&mut self, after: u64, width: u32, answer: Answer, cx: &mut Context<Self>) {
        if !self.shows() {
            let _ = answer.send(Err(Unlooked::NotLive));
            return;
        }
        self.looked_at();
        self.pictures().looks.look(after, width, answer);
        self.answer_look(cx);
    }

    /// The tab's picture changed.
    fn pictured(&mut self, cx: &mut Context<Self>) {
        self.pictures().looks.changed();
        self.answer_look(cx);
    }

    /// Answers the look that waits, if the tab shows something else than
    /// it saw: now, or once the tab may answer again. The picture is
    /// copied here, on the window's thread, and scaled and packed away
    /// from it. One that is the picture the look saw is not answered:
    /// the look waits on.
    fn answer_look(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let pictures = self.pictures();
        if pictures.packing {
            return;
        }
        pictures.later = None;
        match pictures.looks.due(now) {
            Due::No => return,
            Due::In(wait) => {
                pictures.later = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, Self::answer_look);
                }));
                return;
            }
            Due::Now => {}
        }
        // With no picture yet, the look waits for the first.
        let Some(picture) = self.picture_now() else {
            return;
        };
        let pictures = self.pictures();
        let Some(taken) = pictures.looks.take(now) else {
            return;
        };
        pictures.packing = true;
        // What tells the picture the look saw, if this tab answered it.
        let width = taken.width;
        let saw = pictures
            .last
            .and_then(|(seq, wide, mark)| (seq == taken.after && wide == width).then_some(mark));
        cx.spawn(async move |this, cx| {
            let (mark, view) = cx
                .background_executor()
                .spawn(async move {
                    let mark = mark(&picture);
                    (mark, (saw != Some(mark)).then(|| pack(&picture, width)))
                })
                .await;
            let _ = this.update(cx, |tab, cx| {
                let pictures = tab.pictures();
                pictures.packing = false;
                pictures.last = Some((taken.seq, taken.width, mark));
                match view {
                    None => pictures.looks.wait_on(taken),
                    Some(view) => {
                        let looked = view
                            .map(|view| Looked {
                                seq: taken.seq,
                                view,
                            })
                            .ok_or(Unlooked::NotLive);
                        taken.answer.send(looked).ok();
                    }
                }
                tab.answer_look(cx);
            });
        })
        .detach();
    }
}

/// What tells the picture `picture` from another, for all a look needs:
/// a number that two pictures share only if they are the same, but for
/// a chance far smaller than that of a picture lost on the way.
fn mark((width, height, bgra): &Bgra) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut mark = (u64::from(*width) << 32 | u64::from(*height)) ^ 0xcbf2_9ce4_8422_2325;
    let (words, rest) = bgra.as_chunks::<8>();
    for word in words {
        mark = (mark ^ u64::from_le_bytes(*word))
            .wrapping_mul(PRIME)
            .rotate_left(29);
    }
    for byte in rest {
        mark = (mark ^ u64::from(*byte)).wrapping_mul(PRIME);
    }
    mark
}

/// The picture `picture` as a look is answered it: scaled down to
/// `most` pixels wide, if it is wider, never up, and packed as JPEG. No
/// picture comes of one with no pixels, or whose pixels are not as many
/// as its size says.
#[must_use]
pub fn pack((width, height, bgra): &Bgra, most: u32) -> Option<View> {
    let (width, height) = (*width, *height);
    if width == 0 || height == 0 {
        return None;
    }
    // The filter weighs every channel alike, so BGRA scales as RGBA
    // does.
    let whole = image::ImageBuffer::<image::Rgba<u8>, &[u8]>::from_raw(width, height, bgra)?;
    let most = most.max(1);
    let (width, height, scaled) = if width > most {
        let scaled_height = u64::from(height) * u64::from(most) / u64::from(width);
        let scaled_height = u32::try_from(scaled_height).ok()?.max(1);
        let scaled = image::imageops::resize(
            &whole,
            most,
            scaled_height,
            image::imageops::FilterType::Triangle,
        );
        (most, scaled_height, scaled.into_raw())
    } else {
        (width, height, bgra.clone())
    };
    let mut rgb = Vec::with_capacity(scaled.len() / 4 * 3);
    for [blue, green, red, _] in scaled.as_chunks::<4>().0 {
        rgb.extend_from_slice(&[*red, *green, *blue]);
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, QUALITY)
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(View::Picture {
        width,
        height,
        jpeg: base64::engine::general_purpose::STANDARD.encode(jpeg),
    })
}

/// The picture `png`, a PNG, as a look is answered it (see [`pack`]): the
/// whole window's, which the screen is asked for.
#[must_use]
pub fn pack_png(png: &[u8], most: u32) -> Option<View> {
    let picture = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (width, height) = picture.dimensions();
    let mut bgra = picture.into_raw();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    pack(&(width, height, bgra), most)
}

impl Stage {
    /// Answers `answer` what the tab named `tab` shows, for a look from
    /// away from the window, as the human's phone's, which saw it at
    /// `after`: a terminal, and the list of the Mac's windows or of the
    /// Android devices, as text, and a page, a Mac window or an Android
    /// device, as a picture `width` pixels wide at the most, once it
    /// shows something else (see [`Looks`]); or at once, that the stage
    /// has no such tab, or that the tab is of a kind that tells nothing
    /// of itself as it goes, which coxd reads itself, or shows nothing
    /// now.
    pub fn look(
        &mut self,
        tab: TabId,
        after: u64,
        width: u32,
        answer: Answer,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|one| one.id == tab) else {
            let _ = answer.send(Err(Unlooked::NoTab));
            return;
        };
        match &tab.content {
            TabContent::Terminal(terminal) => {
                terminal.update(cx, |terminal, cx| terminal.look(after, answer, cx));
            }
            TabContent::Page { page, .. } => {
                page.update(cx, |page, cx| page.look(after, width, answer, cx));
            }
            TabContent::MacWindow(mirror) => {
                mirror.update(cx, |mirror, cx| mirror.look(after, width, answer, cx));
            }
            TabContent::Android(device) => {
                device.update(cx, |device, cx| device.look(after, width, answer, cx));
            }
            TabContent::Windows(windows) => {
                windows.update(cx, |windows, cx| windows.look(after, answer, cx));
            }
            TabContent::Devices(devices) => {
                devices.update(cx, |devices, cx| devices.look(after, answer, cx));
            }
            TabContent::Document(_)
            | TabContent::Code(_)
            | TabContent::Files(_)
            | TabContent::Changes(_)
            | TabContent::Flow(_)
            | TabContent::Playground(_)
            | TabContent::Diagram(_) => {
                let _ = answer.send(Err(Unlooked::NotLive));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(looked: Result<Looked, Unlooked>) -> (u64, Vec<String>) {
        let Looked {
            seq,
            view: View::Text { lines },
        } = looked.unwrap()
        else {
            panic!("the look is not answered text");
        };
        (seq, lines)
    }

    #[test]
    fn a_look_is_answered_once_the_terminal_shows_something_else() {
        let mut looks = Looks::from(7);
        let now = Instant::now();

        // A first look, which saw nothing, is answered what is there.
        let (answer, mut told) = oneshot::channel();
        looks.look(0, 0, answer);
        assert_eq!(looks.answer(now, || "one\ntwo".to_owned()), None);
        assert_eq!(
            lines(told.try_recv().unwrap()),
            (7, vec!["one".to_owned(), "two".to_owned()])
        );

        // One that saw this waits, with the terminal's text not read,
        // until it changes.
        let (answer, mut told) = oneshot::channel();
        looks.look(7, 0, answer);
        let later = now + EVERY;
        assert_eq!(looks.answer(later, || unreachable!()), None);
        assert!(told.try_recv().is_err());
        looks.changed();
        assert_eq!(looks.answer(later, || "one\ntwo\nthree".to_owned()), None);
        let (seq, said) = lines(told.try_recv().unwrap());
        assert_eq!((seq, said.len()), (8, 3));

        // With no look waiting, a change only counts.
        looks.changed();
        assert_eq!(looks.answer(later + EVERY, || unreachable!()), None);
    }

    #[test]
    fn answers_come_no_more_often_than_every_so_long() {
        let mut looks = Looks::from(1);
        let now = Instant::now();
        let (answer, _told) = oneshot::channel();
        looks.look(0, 0, answer);
        looks.answer(now, String::new);

        let (answer, mut told) = oneshot::channel();
        looks.look(1, 0, answer);
        looks.changed();
        let soon = now + Duration::from_millis(100);
        assert_eq!(
            looks.answer(soon, || unreachable!()),
            Some(Duration::from_millis(150))
        );
        assert!(told.try_recv().is_err());
        looks.changed();
        assert_eq!(looks.answer(now + EVERY, || "late".to_owned()), None);
        assert_eq!(
            lines(told.try_recv().unwrap()),
            (3, vec!["late".to_owned()])
        );
    }

    #[test]
    fn a_newer_look_takes_the_place_of_the_one_that_waited() {
        let mut looks = Looks::from(4);
        let now = Instant::now();
        let (older, mut first) = oneshot::channel();
        looks.look(4, 0, older);
        let (newer, mut second) = oneshot::channel();
        looks.look(4, 0, newer);
        // The older is answered nothing: its end is gone.
        assert!(matches!(
            first.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        ));
        looks.changed();
        looks.answer(now, || "new".to_owned());
        assert_eq!(lines(second.try_recv().unwrap()).0, 5);
    }

    #[test]
    fn a_look_no_one_waits_for_is_let_go_and_one_that_waits_as_the_terminal_goes_is_told() {
        let mut looks = Looks::from(4);
        let (answer, told) = oneshot::channel();
        looks.look(4, 0, answer);
        drop(told);
        looks.changed();
        assert_eq!(looks.answer(Instant::now(), || unreachable!()), None);

        let (answer, mut told) = oneshot::channel();
        looks.look(5, 0, answer);
        drop(looks);
        assert_eq!(told.try_recv().unwrap(), Err(Unlooked::NoTab));
    }

    #[test]
    fn only_the_last_lines_are_told() {
        let mut looks = Looks::from(1);
        let (answer, mut told) = oneshot::channel();
        looks.look(0, 0, answer);
        let text: Vec<String> = (0..LINES + 20).map(|line| line.to_string()).collect();
        looks.answer(Instant::now(), || text.join("\n"));
        let (_, said) = lines(told.try_recv().unwrap());
        assert_eq!(said.len(), LINES);
        assert_eq!(said[0], "20");
    }

    /// A tab that lists the lines it is given, once it is given any,
    /// and counts how often it said them for a look.
    struct Lists {
        tellings: Tellings,
        lines: Option<Vec<String>>,
        said: std::cell::Cell<usize>,
    }

    impl Tells for Lists {
        fn tellings(&mut self) -> &mut Tellings {
            &mut self.tellings
        }

        fn lines_now(&self) -> Option<Vec<String>> {
            self.said.set(self.said.get() + 1);
            self.lines.clone()
        }
    }

    #[gpui::test]
    fn a_look_at_a_list_is_answered_its_lines_once_it_read_others(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        let tab = cx.new(|_| Lists {
            tellings: Tellings::starting(),
            lines: None,
            said: std::cell::Cell::new(0),
        });
        let look_at = |after: u64, cx: &mut gpui::TestAppContext| {
            let (answer, told) = oneshot::channel();
            tab.update(cx, |tab, cx| tab.look(after, answer, cx));
            cx.run_until_parked();
            told
        };
        let reads = |read: &[&str], cx: &mut gpui::TestAppContext| {
            tab.update(cx, |tab, cx| {
                tab.lines = Some(read.iter().map(|line| (*line).to_owned()).collect());
                tab.read_anew(cx);
            });
            cx.run_until_parked();
        };

        // A first look waits for the list to be read, then is answered
        // it.
        let mut told = look_at(0, cx);
        assert!(told.try_recv().is_err());
        reads(&["Notes · List", "Safari"], cx);
        let (seq, said) = lines(told.try_recv().unwrap());
        assert_eq!(said, ["Notes · List", "Safari"]);

        // One that saw it waits, with nothing said, however long, until
        // the tab reads something else.
        let before = tab.read_with(cx, |tab, _| tab.said.get());
        let mut told = look_at(seq, cx);
        cx.executor().advance_clock(EVERY * 8);
        cx.run_until_parked();
        assert!(told.try_recv().is_err());
        assert_eq!(tab.read_with(cx, |tab, _| tab.said.get()), before);
        reads(&["Safari"], cx);
        assert_eq!(
            lines(told.try_recv().unwrap()),
            (seq + 1, vec!["Safari".to_owned()])
        );

        // With no look waiting, what it reads only counts, and the next
        // look, which saw the list before, is answered at once.
        reads(&["Safari", "Xcode"], cx);
        assert_eq!(tab.read_with(cx, |tab, _| tab.said.get()), before + 1);
        cx.executor().advance_clock(EVERY);
        let mut told = look_at(seq + 1, cx);
        assert_eq!(lines(told.try_recv().unwrap()).1, ["Safari", "Xcode"]);
    }

    /// A picture of one colour, `width` by `height`.
    fn plain(width: u32, height: u32, shade: u8) -> Bgra {
        (
            width,
            height,
            vec![shade; width as usize * height as usize * 4],
        )
    }

    /// The size the JPEG in `view` unpacks to, beside the size it says.
    fn unpacked(view: &View) -> ((u32, u32), (u32, u32)) {
        let View::Picture {
            width,
            height,
            jpeg,
        } = view
        else {
            panic!("no picture: {view:?}");
        };
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(jpeg)
            .unwrap();
        assert_eq!(
            image::guess_format(&jpeg).unwrap(),
            image::ImageFormat::Jpeg
        );
        let unpacked = image::load_from_memory(&jpeg).unwrap();
        ((*width, *height), (unpacked.width(), unpacked.height()))
    }

    #[test]
    fn a_picture_is_packed_no_wider_than_asked_and_never_larger_than_it_is() {
        // Wider than asked: scaled down, as high as its shape has it.
        let view = pack(&plain(400, 200, 90), 100).unwrap();
        assert_eq!(unpacked(&view), ((100, 50), (100, 50)));
        // Narrower than asked: as it is.
        let view = pack(&plain(64, 48, 90), 780).unwrap();
        assert_eq!(unpacked(&view), ((64, 48), (64, 48)));
        // The colours keep their places: BGRA in, a red picture out.
        let mut red = plain(16, 16, 0);
        for pixel in red.2.as_chunks_mut::<4>().0 {
            *pixel = [0, 0, 255, 255];
        }
        let View::Picture { jpeg, .. } = pack(&red, 16).unwrap() else {
            panic!("no picture");
        };
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(jpeg)
            .unwrap();
        let pixel = image::load_from_memory(&jpeg).unwrap().to_rgb8()[(8, 8)];
        assert!(
            pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60,
            "{pixel:?}"
        );
        // No picture comes of none, or of one cut short.
        assert_eq!(pack(&(0, 0, Vec::new()), 100), None);
        assert_eq!(pack(&(4, 4, vec![0; 12]), 100), None);
    }

    #[test]
    fn a_png_of_the_whole_window_is_packed_as_a_tab_s_picture_is() {
        let mut red = image::RgbaImage::new(400, 200);
        for pixel in red.pixels_mut() {
            *pixel = image::Rgba([255, 0, 0, 255]);
        }
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(red)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();

        let view = pack_png(&png, 100).unwrap();
        assert_eq!(unpacked(&view), ((100, 50), (100, 50)));
        let View::Picture { jpeg, .. } = view else {
            panic!("no picture");
        };
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(jpeg)
            .unwrap();
        let pixel = image::load_from_memory(&jpeg).unwrap().to_rgb8()[(8, 8)];
        assert!(
            pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60,
            "the colours keep their places: {pixel:?}"
        );
        assert_eq!(pack_png(b"no png", 100), None);
    }

    #[test]
    fn two_pictures_are_told_apart_by_their_pixels_and_their_shape() {
        let one = plain(8, 4, 7);
        assert_eq!(mark(&one), mark(&plain(8, 4, 7)));
        let mut other = plain(8, 4, 7);
        other.2[70] = 8;
        assert_ne!(mark(&one), mark(&other));
        assert_ne!(mark(&one), mark(&plain(4, 8, 7)));
        // The pixels past the last whole word count too.
        let (short, mut long) = ((1, 3, vec![5; 12]), (1, 3, vec![5; 12]));
        long.2[11] = 6;
        assert_ne!(mark(&short), mark(&long));
    }

    /// A tab that has the picture it is given, and counts how often a
    /// look had it keep its pictures coming.
    struct Shown {
        pictures: Pictures,
        picture: Option<Bgra>,
        showing: bool,
        looked_at: usize,
        /// How often its picture was copied for a look.
        copied: std::cell::Cell<usize>,
    }

    impl Pictured for Shown {
        fn pictures(&mut self) -> &mut Pictures {
            &mut self.pictures
        }

        fn picture_now(&self) -> Option<Bgra> {
            self.copied.set(self.copied.get() + 1);
            self.picture.clone()
        }

        fn shows(&self) -> bool {
            self.showing
        }

        fn looked_at(&mut self) {
            self.looked_at += 1;
        }
    }

    fn shown(cx: &mut gpui::TestAppContext, picture: Option<Bgra>) -> gpui::Entity<Shown> {
        use gpui::AppContext as _;
        cx.new(|_| Shown {
            pictures: Pictures::starting(),
            picture,
            showing: true,
            looked_at: 0,
            copied: std::cell::Cell::new(0),
        })
    }

    /// Looks at `tab`, which was seen at `after`, for a picture 100
    /// pixels wide at the most: where the answer comes.
    fn look_at(
        tab: &gpui::Entity<Shown>,
        after: u64,
        cx: &mut gpui::TestAppContext,
    ) -> oneshot::Receiver<Result<Looked, Unlooked>> {
        let (answer, told) = oneshot::channel();
        tab.update(cx, |tab, cx| tab.look(after, 100, answer, cx));
        cx.run_until_parked();
        told
    }

    /// The `seq` and the width of the picture `told` was answered.
    fn seen(told: &mut oneshot::Receiver<Result<Looked, Unlooked>>) -> (u64, u32) {
        let looked = told.try_recv().expect("the look is answered").unwrap();
        let ((width, _), _) = unpacked(&looked.view);
        (looked.seq, width)
    }

    #[gpui::test]
    fn a_look_is_answered_a_picture_of_the_tab_once_it_shows_another(
        cx: &mut gpui::TestAppContext,
    ) {
        let tab = shown(cx, Some(plain(400, 200, 10)));
        // A first look is answered the picture there is, scaled, and has
        // the tab keep its pictures coming.
        let mut told = look_at(&tab, 0, cx);
        let (seq, width) = seen(&mut told);
        assert_eq!(width, 100);
        assert_eq!(tab.read_with(cx, |tab, _| tab.looked_at), 1);
        // The picture stays the tab's.
        assert!(tab.read_with(cx, |tab, _| tab.picture.is_some()));

        // One that saw it waits, with nothing copied, until another
        // picture comes, and then until the tab may answer again.
        let copied = tab.read_with(cx, |tab, _| tab.copied.get());
        let mut told = look_at(&tab, seq, cx);
        cx.executor().advance_clock(EVERY * 2);
        cx.run_until_parked();
        assert!(told.try_recv().is_err());
        assert_eq!(tab.read_with(cx, |tab, _| tab.copied.get()), copied);

        // With no look waiting, a new picture only counts.
        let tab_ = tab.clone();
        let change = |shade: u8, cx: &mut gpui::TestAppContext| {
            tab_.update(cx, |tab, cx| {
                tab.picture = Some(plain(400, 200, shade));
                tab.pictured(cx);
            });
            cx.run_until_parked();
        };
        change(20, cx);
        let (next, _) = seen(&mut told);
        assert_eq!(next, seq + 1);
        change(30, cx);
        assert_eq!(tab.read_with(cx, |tab, _| tab.copied.get()), copied + 1);

        // The next answer comes no sooner than a while after the last.
        let mut told = look_at(&tab, next, cx);
        assert!(told.try_recv().is_err());
        cx.executor().advance_clock(EVERY / 2);
        cx.run_until_parked();
        assert!(told.try_recv().is_err());
        cx.executor().advance_clock(EVERY / 2);
        cx.run_until_parked();
        assert_eq!(seen(&mut told).0, seq + 2);
    }

    #[gpui::test]
    fn a_picture_that_came_again_as_it_was_is_not_answered_again(cx: &mut gpui::TestAppContext) {
        let tab = shown(cx, Some(plain(40, 20, 10)));
        let mut told = look_at(&tab, 0, cx);
        let (seq, _) = seen(&mut told);

        // The same picture comes again, as a Mac window's mirror hands
        // it over while the window stays as it is: the look waits on.
        let mut told = look_at(&tab, seq, cx);
        for _ in 0..3 {
            tab.update(cx, Pictured::pictured);
            cx.executor().advance_clock(EVERY);
            cx.run_until_parked();
        }
        assert!(told.try_recv().is_err());

        // Another one is answered, by the count the tab has by then.
        tab.update(cx, |tab, cx| {
            tab.picture = Some(plain(40, 20, 11));
            tab.pictured(cx);
        });
        cx.executor().advance_clock(EVERY);
        cx.run_until_parked();
        assert_eq!(seen(&mut told).0, seq + 4);

        // One who looks afresh is answered the picture, though it is
        // the one answered last, and so is one who asks it wider.
        let mut told = look_at(&tab, 0, cx);
        cx.executor().advance_clock(EVERY);
        cx.run_until_parked();
        assert_eq!(seen(&mut told).0, seq + 4);
        let (answer, mut told) = oneshot::channel();
        tab.update(cx, |tab, cx| tab.look(seq + 4, 30, answer, cx));
        tab.update(cx, Pictured::pictured);
        cx.executor().advance_clock(EVERY);
        cx.run_until_parked();
        assert_eq!(seen(&mut told), (seq + 5, 30));
    }

    #[gpui::test]
    fn a_look_waits_for_the_first_picture_and_is_told_when_the_tab_shows_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        let tab = shown(cx, None);
        let mut told = look_at(&tab, 0, cx);
        assert!(told.try_recv().is_err());
        tab.update(cx, |tab, cx| {
            tab.picture = Some(plain(40, 20, 10));
            tab.pictured(cx);
        });
        cx.run_until_parked();
        let (seq, _) = seen(&mut told);

        // What it mirrored went, as a window that closed: the look that
        // waits is told, and so is one that comes after.
        let mut told = look_at(&tab, seq, cx);
        tab.update(cx, |tab, _| {
            tab.showing = false;
            tab.pictures.nothing_shown();
        });
        assert_eq!(told.try_recv().unwrap(), Err(Unlooked::NotLive));
        let mut told = look_at(&tab, seq, cx);
        assert_eq!(told.try_recv().unwrap(), Err(Unlooked::NotLive));

        // The tab closes: the look that waits is told it is gone.
        tab.update(cx, |tab, _| tab.showing = true);
        let mut told = look_at(&tab, seq, cx);
        cx.update(|_| drop(tab));
        cx.run_until_parked();
        assert_eq!(told.try_recv().unwrap(), Err(Unlooked::NoTab));
    }
}
