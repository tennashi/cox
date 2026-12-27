//! Android on the settings screen: which SDK Cox runs the emulator and
//! `adb` of, and which folder it reads the virtual devices from (see
//! [`crate::stage::mirror::sdk`]).
//!
//! `SDK` lists every SDK found on this machine, a row each with the
//! versions of its emulator and its `adb`, the one in use lit, and under
//! them the two programs Cox runs, which are another SDK's where the one
//! in use lacks them. `VIRTUAL DEVICES` lists the folders
//! the devices may be in, with how many each holds, and under them the
//! devices of the one in use, with whether each runs.
//!
//! A click on a row keeps its folder as the one to use, in
//! `settings.json` (see [`coxd::settings::Android`]), and a click on the
//! default's takes the choice away. "Choose…" asks for a folder and
//! keeps it, and a folder chosen before stays listed while the screen
//! lives, to go back to. `Rescan` looks again. While a variable of the
//! environment names the folder in use, the other rows are dimmed, and a
//! click on one changes nothing.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use cox_android::avd::{self, Avd, Home};
use cox_android::places::Source;
use cox_android::running::Running;
use cox_android::sdk::{Program, Sdk, Sdks};
use gpui::{Context, Div, FontWeight, PathPromptOptions, Window, div, prelude::*, px, rgb};
use serde_json::Value;

use super::form::{self, Tone};
use super::registry::{self, Shown};
use super::words::{Part, Words};
use crate::stage::mirror::sdk;
use crate::ui::controls::button::Kind;
use crate::vim::hints::Hinted as _;
use coxd::host::paths::shortened;
use coxd::reading::theme::{ASKING, BORDER, CODE, DIM, FAILED, FAINT, FOREGROUND, PANE};
use coxd::settings::{ANDROID, Android};

/// A folder the pane chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Folder {
    /// The SDK.
    Sdk,
    /// The virtual devices'.
    Avd,
}

impl Folder {
    /// Its key in the settings' `android`, which a test finds its
    /// controls by too, as `android-sdk-rescan`.
    const fn key(self) -> &'static str {
        match self {
            Self::Sdk => Android::SDK,
            Self::Avd => Android::AVD,
        }
    }

    /// What heads its part of the pane.
    const fn heading(self) -> &'static str {
        match self {
            Self::Sdk => "SDK",
            Self::Avd => "VIRTUAL DEVICES",
        }
    }

    /// What it is called in what the pane tells of itself.
    const fn noun(self) -> &'static str {
        match self {
            Self::Sdk => "SDK",
            Self::Avd => "AVD folder",
        }
    }
}

/// A folder found, as a row of its list.
struct Candidate {
    source: Source,
    folder: PathBuf,
    /// What it holds, as `emulator 36.2.12 · adb 36.0.0` or `2 AVDs`.
    holds: String,
    /// What it lacks, in a word.
    lacks: Option<&'static str>,
    /// Whether it is the one in use.
    runs: bool,
}

impl Candidate {
    /// What a click on it keeps: its folder, or no choice for the
    /// default's.
    fn choice(&self) -> Option<PathBuf> {
        (self.source != Source::Default).then(|| self.folder.clone())
    }

    /// What `cox --inspect state` says of it.
    fn described(&self) -> String {
        let holds = if self.holds.is_empty() {
            String::new()
        } else {
            format!(" {}", self.holds)
        };
        let lacks = self.lacks.map_or_default(|lacks| format!(" [{lacks}]"));
        let runs = if self.runs { " (in use)" } else { "" };
        let folder = shortened(&self.folder);
        format!("{}{holds}{lacks} {folder}{runs}", self.source)
    }
}

/// What a program of an SDK is, as `emulator 36.2.12`.
fn versioned(name: &str, program: Option<&Program>) -> Option<String> {
    let version = program?.version.as_deref();
    Some(version.map_or_else(|| name.to_owned(), |version| format!("{name} {version}")))
}

/// What was found of Android on this machine.
struct Found {
    sdks: Sdks,
    /// The folders the devices may be in, the one in use first.
    homes: Vec<Home>,
    running: Vec<Running>,
}

impl Found {
    /// Looks for the SDKs and the devices' folders, with those of
    /// `earlier`, chosen before, that are there still, and for the
    /// emulators running. It reads folders, so it is not for where the
    /// window draws.
    fn look(earlier: &Earlier) -> Self {
        let mut sdks = sdk::sdks();
        for root in &earlier.sdks {
            if root.is_dir() && sdks.found.iter().all(|sdk| &sdk.root != root) {
                sdks.found.push(Sdk::at(Source::Chosen, root.clone()));
            }
        }
        let mut homes = sdk::avd_homes();
        for folder in &earlier.avds {
            if folder.is_dir() && homes.iter().all(|home| &home.folder != folder) {
                homes.push(Home {
                    source: Source::Chosen,
                    avds: avd::in_folder(folder),
                    folder: folder.clone(),
                });
            }
        }
        Self {
            sdks,
            homes,
            running: sdk::running(),
        }
    }

    /// The rows of `folder`'s list.
    fn candidates(&self, folder: Folder) -> Vec<Candidate> {
        match folder {
            Folder::Sdk => {
                let in_use = self.sdks.in_use;
                let rows = self.sdks.found.iter().enumerate().map(|(at, sdk)| {
                    let holds = [
                        versioned("emulator", sdk.emulator.as_ref()),
                        versioned("adb", sdk.adb.as_ref()),
                    ];
                    Candidate {
                        source: sdk.source,
                        folder: sdk.root.clone(),
                        holds: holds.into_iter().flatten().collect::<Vec<_>>().join(" · "),
                        lacks: sdk.emulator.is_none().then_some("no emulator"),
                        runs: in_use == Some(at),
                    }
                });
                rows.collect()
            }
            Folder::Avd => {
                let rows = self.homes.iter().enumerate().map(|(at, home)| Candidate {
                    source: home.source,
                    folder: home.folder.clone(),
                    holds: match home.avds.len() {
                        1 => "1 AVD".to_owned(),
                        count => format!("{count} AVDs"),
                    },
                    lacks: None,
                    runs: at == 0,
                });
                rows.collect()
            }
        }
    }

    /// The devices of the folder in use.
    fn avds(&self) -> &[Avd] {
        self.homes.first().map_or(&[], |home| &home.avds)
    }

    /// The emulator running `avd`, if one is.
    fn running(&self, avd: &Avd) -> Option<&Running> {
        self.running.iter().find(|one| one.device == avd.name)
    }
}

/// The folders the human chose before, while the screen lives, which
/// stay listed after another is chosen.
#[derive(Clone, Default)]
struct Earlier {
    sdks: Vec<PathBuf>,
    avds: Vec<PathBuf>,
}

impl Earlier {
    /// Keeps in mind what the settings name now.
    fn remember(&mut self) {
        let kept = coxd::settings::android();
        for (known, chosen) in [(&mut self.sdks, kept.sdk), (&mut self.avds, kept.avd)] {
            if let Some(chosen) = chosen
                && !known.contains(&chosen)
            {
                known.push(chosen);
            }
        }
    }
}

/// What `avd` is, as the line under its name says it: the Android it
/// runs, and the phone it is made as.
fn what(avd: &Avd) -> String {
    let what = [
        avd.api.as_ref().map(|api| format!("Android API {api}")),
        avd.model.clone(),
    ];
    what.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// How `running`, the emulator of a device, stands, in a word or two.
fn stands(running: Option<&Running>) -> String {
    match running {
        Some(running) => match running.adb_serial() {
            Some(serial) => format!("Running · {serial}"),
            None => "Running".to_owned(),
        },
        None => "Stopped".to_owned(),
    }
}

/// Android's folders, as a pane.
pub struct AndroidSection {
    /// What was found last, once the pane looked.
    found: Option<Found>,
    earlier: Earlier,
    /// The folder whose `Rescan` was clicked last, until another look.
    rescanned: Option<Folder>,
    /// Why what the human last chose is not kept.
    failed: Option<String>,
    words: Words,
}

impl AndroidSection {
    /// The section, with what the settings choose now, writing what it
    /// says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        let mut section = Self {
            found: None,
            earlier: Earlier::default(),
            rescanned: None,
            failed: None,
            words,
        };
        section.look(None, cx);
        section
    }

    /// Looks again, as `settings.json` changed.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.look(None, cx);
    }

    /// Whether the pane looked, and found no emulator to run.
    #[must_use]
    pub fn lacks_emulator(&self) -> bool {
        self.found
            .as_ref()
            .is_some_and(|found| found.sdks.emulator.is_none())
    }

    /// Looks for the folders, off the window's thread, and shows what is
    /// found, as looked for again by the `Rescan` of `rescanned`, if by
    /// one.
    fn look(&mut self, rescanned: Option<Folder>, cx: &mut Context<Self>) {
        self.earlier.remember();
        let earlier = self.earlier.clone();
        registry::off_window(
            move || Found::look(&earlier),
            move |section: &mut Self, found, cx| {
                section.found = Some(found);
                section.rescanned = rescanned;
                cx.notify();
            },
            cx,
        );
    }

    /// Keeps `chosen` as `folder` in the settings, or no choice with
    /// none, and shows what Cox uses with it.
    fn keep(&mut self, folder: Folder, chosen: Option<&Path>, cx: &mut Context<Self>) {
        let named = chosen.map(|chosen| {
            let named = chosen.to_str().map(Value::from);
            named.with_context(|| format!("{} cannot be written there", chosen.display()))
        });
        let kept = named
            .transpose()
            .and_then(|value| coxd::settings::keep_within(ANDROID, folder.key(), value));
        self.failed = kept.err().map(|error| {
            tracing::error!("Android's {} is not kept: {error:#}", folder.key());
            format!("Cox cannot keep it: {error:#}")
        });
        self.look(None, cx);
        cx.notify();
    }

    /// Asks the human for a folder, and keeps it as `folder`.
    fn ask(folder: Folder, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = match chosen.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.swap_remove(0),
                Ok(Err(error)) => {
                    tracing::error!("no folder chosen: {error:#}");
                    return;
                }
                _ => return,
            };
            this.update(cx, |section, cx| section.keep(folder, Some(&chosen), cx))
                .ok();
        })
        .detach();
    }

    /// What the section shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self) -> Vec<String> {
        let Some(found) = &self.found else {
            return vec!["Android: not looked for".to_owned()];
        };
        let program = |program: Option<&PathBuf>| {
            program.map_or_else(|| "Not found".to_owned(), |program| shortened(program))
        };
        let mut lines = Vec::new();
        for folder in [Folder::Sdk, Folder::Avd] {
            let noun = folder.noun();
            let candidates = found.candidates(folder);
            let just_now = if self.rescanned == Some(folder) {
                " · just now"
            } else {
                ""
            };
            lines.push(format!(
                "Android {noun}s: {} found{just_now}",
                candidates.len()
            ));
            for (at, candidate) in candidates.iter().enumerate() {
                lines.push(format!(
                    "Android {noun} candidate {at}: {}",
                    candidate.described()
                ));
            }
            if folder == Folder::Sdk {
                let (emulator, adb) = (&found.sdks.emulator, &found.sdks.adb);
                lines.push(format!("Android emulator: {}", program(emulator.as_ref())));
                lines.push(format!("Android adb: {}", program(adb.as_ref())));
            }
        }
        for avd in found.avds() {
            let what = what(avd);
            let stands = stands(found.running(avd));
            let sep = if what.is_empty() { "" } else { ", " };
            lines.push(format!("Android AVD {:?}: {what}{sep}{stands}", avd.title));
        }
        if let Some(why) = &self.failed {
            lines.push(format!("Android: {why}"));
        }
        lines
    }

    /// The part of the pane of `folder`: its heading, how many were
    /// found, `Rescan` and "Choose…", and a row for each found.
    fn render_folder(
        &self,
        folder: Folder,
        found: &Found,
        words: &mut Part,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = folder.key();
        let candidates = found.candidates(folder);
        let fixed = candidates
            .iter()
            .any(|candidate| candidate.runs && matches!(candidate.source, Source::Variable(_)));
        let just_now = self.rescanned == Some(folder);
        let rescan = registry::small(
            format!("android-{key}-rescan").into(),
            "Rescan",
            Kind::Plain,
        )
        .on_hint_click(cx.listener(move |section, _, _, cx| section.look(Some(folder), cx)));
        let choose = registry::small(
            format!("android-{key}-choose").into(),
            "Choose…",
            Kind::Plain,
        )
        .on_hint_click(cx.listener(move |_, _, window, cx| Self::ask(folder, window, cx)));
        let head = registry::found_head(
            words.heading(folder.heading()),
            Some(candidates.len()),
            just_now,
        )
        .child(rescan)
        .child(choose);
        let mut list = registry::candidates();
        for (at, candidate) in candidates.iter().enumerate() {
            let shown = Shown {
                source: candidate.source.to_string(),
                version: (!candidate.holds.is_empty()).then(|| candidate.holds.clone()),
                tag: candidate.lacks.map(Into::into),
                runs: candidate.runs,
            };
            let path = shortened(&candidate.folder);
            let said = words.code(&path, if candidate.runs { CODE } else { FAINT });
            let choice = candidate.choice();
            list = list.child(registry::candidate(
                format!("android-{key}-candidate-{at}").into(),
                at,
                &shown,
                said,
                fixed,
                cx.listener(move |section, _, _, cx| {
                    section.keep(folder, choice.as_deref(), cx);
                }),
            ));
        }
        if candidates.is_empty() {
            list = list.child(registry::none_found(registry::not_found()));
        }
        registry::section().child(head).child(list)
    }

    /// The line of the program Cox runs as `name`, where it is, or that
    /// none is found.
    fn render_program(name: &'static str, program: Option<&PathBuf>, words: &mut Part) -> Div {
        let said = match program {
            Some(program) => words.code(&shortened(program), CODE),
            None => words.note("Not found", ASKING),
        };
        div()
            .debug_selector(move || format!("android-{name}"))
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w(px(64.))
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .text_color(rgb(DIM))
                    .child(name),
            )
            .child(said)
    }

    /// The devices of the folder in use, a row each, or that it has none.
    fn render_avds(found: &Found, words: &mut Part) -> Div {
        let avds = found.avds();
        if avds.is_empty() {
            return div()
                .debug_selector(|| "android-no-avds".to_owned())
                .child(words.note("None", FAINT));
        }
        let mut list = div()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANE))
            .overflow_hidden();
        for (at, avd) in avds.iter().enumerate() {
            let running = found.running(avd);
            let tone = if running.is_some() {
                Tone::Well
            } else {
                Tone::Off
            };
            let what = what(avd);
            list = list.child(
                div()
                    .debug_selector(move || format!("android-avd-{at}"))
                    .min_h(px(40.))
                    .px_3()
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .when(at > 0, |row| row.border_t_1().border_color(rgb(BORDER)))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(FOREGROUND))
                            .child(avd.title.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(FAINT))
                            .child(what),
                    )
                    .child(form::pill(tone, stands(running))),
            );
        }
        list
    }
}

impl Render for AndroidSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        let failed = self.failed.as_ref().map(|why| words.note(why, FAILED));
        let pane = div().flex().flex_col().gap(px(22.)).children(failed);
        let Some(found) = &self.found else {
            return pane;
        };
        let sdk = self.render_folder(Folder::Sdk, found, &mut words, cx);
        let programs = form::rows()
            .gap(px(4.))
            .child(Self::render_program(
                "emulator",
                found.sdks.emulator.as_ref(),
                &mut words,
            ))
            .child(Self::render_program(
                "adb",
                found.sdks.adb.as_ref(),
                &mut words,
            ));
        let avd = self.render_folder(Folder::Avd, found, &mut words, cx);
        let avds = Self::render_avds(found, &mut words);
        pane.child(sdk.child(programs)).child(avd.child(avds))
    }
}
