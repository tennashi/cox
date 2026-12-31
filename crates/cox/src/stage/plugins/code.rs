//! What the window adds to the code that the Map page shows, which coxd
//! reads from its files: that of a function (see
//! [`coxd::map::Part::Code`]), and the specification of a contract. It is
//! the colors of its syntax (see [`colored`] and [`specified`]), and, at
//! `cox://api/code/<ask>`, what the language servers of the code tabs say
//! of the names in it (see [`Servers`]): how the file's server is, what a
//! name is, and where it is defined.
//!
//! The stage answers its pages on threads of their own, and the servers
//! are the window's: what a page asks goes to the window (see [`start`]),
//! which asks the server, and tells the page once the server says. A page
//! waits for no server to start, but is told that it does, and asks again.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use cox_editor::buffer::Buffer;
use cox_editor::language::Language;
use cox_editor::line::LINE_LENGTH;
use cox_editor::lsp::{Client, Encoding, OpenFile, Position};
use cox_editor::syntax::Syntax;
use gpui::{App, AsyncApp, Entity, Task};
use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use url::Url;

use crate::stage::files::servers::{LanguageServer, Servers};

/// How long a page waits for what a server says.
const PATIENCE: Duration = Duration::from_secs(10);

/// What coxd `told` of the code of a function, as JSON, with the colors of
/// its lines, as `colors` beside them: of each line, the stretches that are
/// something, each as the columns it starts and ends at, in UTF-16 units,
/// and what it is (see [`cox_editor::language::Highlight::name`]). It is as
/// coxd told it where the editor does not know the file's language, or the
/// file does not say those lines any longer.
#[must_use]
pub fn colored(told: String) -> String {
    let Ok(mut answer) = serde_json::from_str::<Value>(&told) else {
        return told;
    };
    let Some(colors) = answer.get("code").and_then(colors) else {
        return told;
    };
    answer["code"]["colors"] = colors;
    answer.to_string()
}

/// The colors of the lines of `code`, by the syntax of all of its file, in
/// which a method is in its type.
fn colors(code: &Value) -> Option<Value> {
    let path = Path::new(code.get("path")?.as_str()?);
    let first = usize::try_from(code.get("line")?.as_u64()?).ok()?;
    let lines = code.get("lines")?.as_array()?;
    let language = Language::of_path(path)?;
    let buffer = Buffer::new(&std::fs::read_to_string(path).ok()?);
    let numbered = || (first.saturating_sub(1)..).zip(lines);
    if numbered().any(|(at, line)| line.as_str() != Some(&*buffer.line(at))) {
        return None;
    }
    highlighted(language, &buffer, numbered().map(|(at, _)| at))
}

/// Adds to each file of `model`, the specification of a contract as coxd
/// tells it, the `colors` of its lines, as [`colored`] does, and, for the
/// page to ask of the names in it, its absolute `path`, where it is a file
/// of the project in `project`.
pub fn specified(project: &Path, model: &mut Value) {
    let folder = model.get("folder").and_then(Value::as_str);
    let folder = folder.map(PathBuf::from);
    let files = model.get_mut("files").and_then(Value::as_array_mut);
    for file in files.into_iter().flatten() {
        let Some(name) = file.get("name").and_then(Value::as_str) else {
            continue;
        };
        let path = (folder.as_ref()).and_then(|folder| within(project, &folder.join(name)));
        let lines = file.get("lines").and_then(Value::as_array);
        let colors = Language::of_path(Path::new(name))
            .zip(lines)
            .and_then(|(language, lines)| {
                let lines: Vec<&str> = lines.iter().filter_map(Value::as_str).collect();
                let buffer = Buffer::new(&lines.join("\n"));
                highlighted(language, &buffer, 0..lines.len())
            });
        file["path"] = json!(path);
        file["colors"] = json!(colors);
    }
}

/// The colors of `lines` of `buffer`, from 0, written in `language`.
fn highlighted(
    language: &'static Language,
    buffer: &Buffer,
    lines: impl Iterator<Item = usize>,
) -> Option<Value> {
    let syntax = Syntax::parse(language, buffer, None)?;
    let of = |at| {
        let line = buffer.line(at);
        let spans = syntax.highlights(buffer, at, LINE_LENGTH).into_iter();
        let mut columns = Columns::of(&line);
        let spans = spans
            .map(|(span, what)| json!([columns.at(span.start), columns.at(span.end), what.name()]));
        spans.collect::<Value>()
    };
    Some(lines.map(of).collect())
}

/// The columns of a line in UTF-16 units, as a page counts them, by its
/// bytes, asked in their order.
struct Columns<'l> {
    line: &'l str,
    byte: usize,
    column: usize,
}

impl<'l> Columns<'l> {
    fn of(line: &'l str) -> Self {
        Self {
            line,
            byte: 0,
            column: 0,
        }
    }

    /// The column of `byte`, where a character starts, or the line ends.
    fn at(&mut self, byte: usize) -> usize {
        self.column += self.line[self.byte..byte].encode_utf16().count();
        self.byte = byte;
        self.column
    }
}

/// What a page asks of the code of a file, through the window.
struct Ask {
    /// The folder the page's plugins are of, which says the project's
    /// servers.
    root: PathBuf,
    path: PathBuf,
    /// What the file says now.
    text: Buffer,
    what: What,
    answer: Sender<Value>,
}

enum What {
    /// How the server of the file is, which it starts.
    Server,
    /// What the name at a place is, as the page counts it, in UTF-16.
    Hover(Position),
    /// Where the name there is defined.
    Definition(Position),
}

/// Where what the pages ask goes, to the window that listens.
static ASKS: Mutex<Option<UnboundedSender<Ask>>> = Mutex::new(None);

/// What `cox://api/code/<what>` tells a page of the plugins of `root` that
/// asks with `query`, as JSON, whose `state` is how the file's server is:
/// `none` where the project and Cox know none, `starting`, `failed`,
/// `working`, when it answers less well than it will, or `ready`; or
/// `changed`, where the line asked of does not say what the page shows,
/// for the page to read the code again. `says` is what a code tab says of
/// the server, if anything.
///
/// - `server`: that alone.
/// - `hover`: what the server says of a name, as `html`, or null, and the
///   columns it says it of, `from` and `to`, if it tells them.
/// - `definition`: where the name is defined, as `places`, each a `path`,
///   the `file` that is from the project's folder, or null out of it, and
///   a `line`, from 1; none given when the server did not say.
///
/// The query names the file, `path`, by its absolute path, and for a name,
/// the `line`, from 1, the `column`, in UTF-16 units from 0, and the `text`
/// of the line as the page shows it. Nothing of a file that is not in the
/// project (see [`within`]), or that does not read as text.
#[must_use]
pub fn told(root: &Path, what: &str, query: &str) -> Option<Value> {
    let asked = |name: &str| {
        url::form_urlencoded::parse(query.as_bytes())
            .find_map(|(one, value)| (one == name).then(|| value.into_owned()))
    };
    let path = within(coxd::map::project_of(root), Path::new(&asked("path")?))?;
    let text = Buffer::new(&std::fs::read_to_string(&path).ok()?);
    let place = || {
        let line = asked("line")?.parse::<u32>().ok()?.checked_sub(1)?;
        let character = asked("column")?.parse().ok()?;
        Some(Position { line, character })
    };
    let what = match what {
        "server" => What::Server,
        "hover" => What::Hover(place()?),
        "definition" => What::Definition(place()?),
        _ => return None,
    };
    if let What::Hover(place) | What::Definition(place) = &what {
        let line = usize::try_from(place.line).ok()?;
        if line >= text.lines() || asked("text")? != text.line(line) {
            return Some(json!({ "state": "changed", "says": null }));
        }
    }
    let (answer, answered) = mpsc::channel();
    let ask = Ask {
        root: root.to_owned(),
        path,
        text,
        what,
        answer,
    };
    let heard = (ASKS.lock().ok())
        .and_then(|asks| asks.as_ref()?.send(ask).ok())
        .is_some();
    if !heard {
        return Some(json!({ "state": "none", "says": null }));
    }
    let late = json!({
        "state": "working",
        "says": "The language server did not answer in time",
    });
    Some(answered.recv_timeout(PATIENCE).unwrap_or(late))
}

/// The file at `path`, an absolute path, of the project in `project`, by its
/// path from there whatever links lead to it: nothing of what is no file,
/// or is outside the project once its links are followed.
fn within(project: &Path, path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let real = path.canonicalize().ok().filter(|path| path.is_file())?;
    let of_project = real.strip_prefix(project.canonicalize().ok()?).ok()?;
    Some(project.join(of_project))
}

/// Has the language servers the window holds (see [`Servers`]) answer what
/// the pages ask from now on.
pub fn start(cx: &mut App) {
    let asks = listen();
    cx.spawn(async move |cx| answer(asks, cx).await).detach();
}

fn listen() -> UnboundedReceiver<Ask> {
    let (asks, heard) = unbounded_channel();
    if let Ok(mut now) = ASKS.lock() {
        *now = Some(asks);
    }
    heard
}

async fn answer(mut asks: UnboundedReceiver<Ask>, cx: &mut AsyncApp) {
    let mut asked = Asked::default();
    while let Some(ask) = asks.recv().await {
        if cx.update(|cx| asked.ask(ask, cx)).is_err() {
            break;
        }
    }
}

/// What the window holds of what the pages asked.
#[derive(Default)]
struct Asked {
    /// The file asked of last, open on its server: one with none open lets
    /// go of what it knows of the project.
    held: Option<Held>,
    /// What is asked of a name, of each kind the last: a page points at one
    /// name at a time, and one that waits for a slow server keeps a thread
    /// from answering the others.
    hover: Option<Waiting>,
    definition: Option<Waiting>,
}

struct Held {
    server: Entity<LanguageServer>,
    path: PathBuf,
    document: OpenFile,
}

/// A page that waits for what a server says of a name.
struct Waiting {
    answer: Sender<Value>,
    /// How the server was as it was asked.
    stands: Value,
    _asking: Task<()>,
}

impl Drop for Waiting {
    /// Tells the page, if it waits still, how the server is, and nothing of
    /// the name.
    fn drop(&mut self) {
        let _ = self.answer.send(self.stands.take());
    }
}

impl Asked {
    /// Asks the server of the file what `ask` asks, starting it if it was
    /// not, for its answer to go to the page once it comes.
    fn ask(&mut self, ask: Ask, cx: &mut App) {
        let server = (cx.try_global::<Servers>().cloned())
            .and_then(|servers| servers.of(&ask.root, &ask.path, cx));
        let Some(server) = server else {
            let _ = ask.answer.send(json!({ "state": "none", "says": null }));
            return;
        };
        let known = server.read(cx);
        let stands = json!({ "state": known.stands().name(), "says": known.said() });
        let client = known.client();
        let Some((client, document)) = client.and_then(|client| {
            let document = self.hold(&server, known, client, &ask)?;
            Some((client, document))
        }) else {
            let _ = ask.answer.send(stands);
            return;
        };
        let Ask {
            root,
            text,
            what,
            answer,
            ..
        } = ask;
        // As the server counts it.
        let counted = client.encoding();
        let at = |place| counted.position(&text, Encoding::Utf16.point(&text, place));
        match what {
            What::Server => {
                let _ = answer.send(stands);
            }
            What::Hover(place) => {
                let said = client.hover(document, at(place));
                let (told, page) = (stands.clone(), answer.clone());
                let asking = cx.spawn(async move |_| {
                    let hover = said.await.unwrap_or_else(|error| {
                        tracing::debug!("no hover: {error}");
                        None
                    });
                    let mut told = told;
                    told["html"] =
                        (hover.as_ref()).map_or(Value::Null, |hover| html(&hover.markdown).into());
                    let of = hover.and_then(|hover| hover.range).map(|range| {
                        let page =
                            |place| Encoding::Utf16.position(&text, counted.point(&text, place));
                        page(range.start)..page(range.end)
                    });
                    if let Some(of) = of
                        && of.contains(&place)
                        && of.start.line == of.end.line
                    {
                        told["from"] = of.start.character.into();
                        told["to"] = of.end.character.into();
                    }
                    let _ = page.send(told);
                });
                self.hover = Some(Waiting {
                    answer,
                    stands,
                    _asking: asking,
                });
            }
            What::Definition(place) => {
                let said = client.definition(document, at(place));
                let (told, page) = (stands.clone(), answer.clone());
                let project = coxd::map::project_of(&root).to_owned();
                let asking = cx.spawn(async move |_| {
                    let mut told = told;
                    match said.await {
                        Ok(found) => {
                            let places = found.into_iter().map(|found| {
                                place_of(&project, &found.path, found.range.start.line)
                            });
                            told["places"] = places.collect();
                        }
                        Err(error) => tracing::debug!("no definition: {error}"),
                    }
                    let _ = page.send(told);
                });
                self.definition = Some(Waiting {
                    answer,
                    stands,
                    _asking: asking,
                });
            }
        }
    }

    /// The file `ask` is of, as it says now, open on `client`, that of
    /// `server`, in place of the one asked of before.
    fn hold(
        &mut self,
        server: &Entity<LanguageServer>,
        known: &LanguageServer,
        client: &Client,
        ask: &Ask,
    ) -> Option<&OpenFile> {
        let text = ask.text.text();
        let held = self.held.as_ref();
        let same = held.is_some_and(|held| held.server == *server && held.path == ask.path);
        if !same {
            // Open before the one before it closes, for the server to keep
            // the project they are both of.
            self.held = Some(Held {
                document: client.open(&ask.path, known.language_of(&ask.path)?, &text)?,
                server: server.clone(),
                path: ask.path.clone(),
            });
        }
        let document = &self.held.as_ref()?.document;
        document.change(&text);
        Some(document)
    }
}

/// Where a server found a name, on `line`, from 0, of the file at `path`,
/// for a page of the project in `project`: a file of the project by the
/// path the map has it by, whatever links the server followed to it.
fn place_of(project: &Path, path: &Path, line: u32) -> Value {
    let own = within(project, path);
    let file = (own.as_ref()).and_then(|own| own.strip_prefix(project).ok());
    json!({
        "path": own.as_deref().unwrap_or(path),
        "file": file,
        "line": line + 1,
    })
}

/// `markdown`, what a server says of a name, as HTML for a page of Cox's
/// own, which may do things: it is the text of whoever wrote the code, a
/// dependency's too. HTML in it is text, a link goes to the web or is its
/// text, a picture is what it says in its place, and code is colored as the
/// page colors it, by a class for what each stretch is, as `h-keyword`.
fn html(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut events = Vec::new();
    // Whether each link around goes to the web.
    let mut links = Vec::new();
    // The code of the block around, with its language.
    let mut block: Option<(Option<&'static Language>, String)> = None;
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                let language = match &kind {
                    CodeBlockKind::Fenced(info) => {
                        let name = info.split([',', ' ', '{']).next();
                        name.and_then(Language::named)
                    }
                    CodeBlockKind::Indented => None,
                };
                block = Some((language, String::new()));
            }
            Event::End(TagEnd::CodeBlock) => {
                let (language, code) = block.take().unwrap_or_default();
                let code = code_html(language, &code);
                events.push(Event::Html(
                    format!("<pre><code>{code}</code></pre>\n").into(),
                ));
            }
            Event::Text(text) if let Some((_, code)) = &mut block => code.push_str(&text),
            Event::Html(text) | Event::InlineHtml(text) => events.push(Event::Text(text)),
            Event::Start(Tag::Link { ref dest_url, .. }) => {
                let web =
                    Url::parse(dest_url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
                links.push(web);
                events.extend(web.then_some(event));
            }
            Event::End(TagEnd::Link) => {
                events.extend(links.pop().unwrap_or_default().then_some(event));
            }
            Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => {}
            event => events.push(event),
        }
    }
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    html
}

/// `code` as HTML, colored where its `language` is known.
fn code_html(language: Option<&'static Language>, code: &str) -> String {
    let code = code.strip_suffix('\n').unwrap_or(code);
    let buffer = Buffer::new(code);
    let syntax = language.and_then(|language| Syntax::parse(language, &buffer, None));
    let mut html = String::new();
    for at in 0..buffer.lines() {
        if at > 0 {
            html.push('\n');
        }
        let line = buffer.line(at);
        let spans =
            (syntax.as_ref()).map_or_default(|syntax| syntax.highlights(&buffer, at, LINE_LENGTH));
        let mut told = 0;
        for (span, what) in spans {
            escape(&line[told..span.start], &mut html);
            let class = what.name().replace('.', "-");
            let _ = write!(html, "<span class=\"h-{class}\">");
            escape(&line[span.clone()], &mut html);
            html.push_str("</span>");
            told = span.end;
        }
        escape(&line[told..], &mut html);
    }
    html
}

/// Writes `text` on `html`, as Markdown's own text is.
fn escape(text: &str, html: &mut String) {
    let text = Event::Text(CowStr::Borrowed(text));
    pulldown_cmark::html::push_html(html, std::iter::once(text));
}

#[cfg(test)]
mod tests {
    use coxd::testing::scratch;

    use super::*;

    /// What coxd tells of the lines of `path` from `line`, which are `lines`.
    fn told(path: &Path, line: usize, lines: &[&str]) -> String {
        json!({ "tag": "t", "code": { "path": path, "line": line, "lines": lines } }).to_string()
    }

    fn colors_of(told: String) -> Option<Value> {
        let answer: Value = serde_json::from_str(&colored(told)).unwrap();
        answer["code"].get("colors").cloned()
    }

    #[test]
    fn code_is_colored_in_its_place_by_columns_a_page_counts() {
        let folder = scratch::made("map-colored");
        let path = folder.join("cart.ts");
        // The line alone is no code of the language.
        let method = "  /* \u{3042}\u{1f600} */ get size(): number {";
        std::fs::write(
            &path,
            format!("class Cart {{\n{method}\n    return 1;\n  }}\n}}\n"),
        )
        .unwrap();

        let colors = colors_of(told(&path, 2, &[method, "    return 1;"])).unwrap();
        let first = colors[0].as_array().unwrap();
        assert_eq!(first[0], json!([2, 11, "comment"]));
        assert!(first.contains(&json!([12, 15, "keyword"])), "{colors}");
        assert!(
            colors[1]
                .as_array()
                .unwrap()
                .contains(&json!([4, 10, "keyword"]))
        );
    }

    #[test]
    fn code_the_file_no_longer_says_or_of_no_known_language_has_no_colors() {
        let folder = scratch::made("map-uncolored");
        let path = folder.join("cart.ts");
        std::fs::write(&path, "let a = 1;\n").unwrap();
        assert_eq!(colors_of(told(&path, 1, &["let b = 1;"])), None);
        assert_eq!(colors_of(told(&path, 9, &["let a = 1;"])), None);
        assert_eq!(
            colors_of(told(&folder.join("gone.ts"), 1, &["let a = 1;"])),
            None
        );
        let plain = folder.join("cart.unknown");
        std::fs::write(&plain, "let a = 1;\n").unwrap();
        assert_eq!(colors_of(told(&plain, 1, &["let a = 1;"])), None);

        let none = r#"{"tag":"t","code":null,"why":"cart.ts is gone."}"#;
        assert_eq!(colored(none.to_owned()), none);
    }

    #[test]
    fn a_specification_is_colored_and_its_files_of_the_project_have_paths() {
        let project = scratch::made("map-specified");
        let folder = project.join("specs/orders");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(project.join("specs/retry.qnt"), "").unwrap();
        let file =
            |name: &str| json!({ "name": name, "lines": ["module m {", "  // \u{3042}", "}"] });
        let mut model = json!({
            "folder": folder,
            "files": [file("../retry.qnt"), file("gone.qnt"), file("notes.unknown")],
        });
        specified(&project, &mut model);
        let of = |at: usize, what: &str| model["files"][at][what].clone();
        assert_eq!(of(0, "path"), json!(project.join("specs/retry.qnt")));
        assert_eq!(of(1, "path"), Value::Null);
        assert_eq!(of(0, "colors")[0][0], json!([0, 6, "keyword"]));
        assert_eq!(of(0, "colors")[1], json!([[2, 6, "comment"]]));
        assert_eq!(of(2, "colors"), Value::Null);

        // A specification of a pattern's own is no file of the project's.
        let mut library = json!({ "files": [file("retry.qnt")] });
        specified(&project, &mut library);
        assert_eq!(library["files"][0]["path"], Value::Null);
        assert!(library["files"][0]["colors"].is_array());
    }

    #[test]
    fn what_a_server_says_does_nothing_on_the_page() {
        let html = html(concat!(
            "<script>alert(1)</script>\n\n",
            "An <img src=x onerror=alert(1)> and [it](javascript:alert(1)), ",
            "[a file](file:///etc/passwd), [the *docs*](https://example.com/a?b=1&c=\"),\n",
            "![a picture](https://example.com/track.png)\n\n",
            "```<script>\n</code><script>\n```\n",
        ));
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("javascript:"), "{html}");
        assert!(!html.contains("file:"), "{html}");
        assert!(
            html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{html}"
        );
        assert!(html.contains("and it, a file, "), "{html}");
        assert!(html.contains("a picture"), "{html}");
        assert!(html.contains("\">the <em>docs</em></a>"), "{html}");
        assert!(
            html.contains("<pre><code>&lt;/code&gt;&lt;script&gt;</code></pre>"),
            "{html}"
        );
        assert_eq!(html.matches("href=").count(), 1, "{html}");
    }

    #[test]
    fn a_block_of_code_a_server_says_is_colored() {
        let html = html("```typescript\nconst a: Array<string> = \"<b>\";\n\nlet b\n```\n");
        assert!(
            html.starts_with("<pre><code><span class=\"h-keyword\">const</span>"),
            "{html}"
        );
        assert!(html.contains("&lt;"), "{html}");
        assert!(
            !html.contains("<b>") && !html.contains("<string>"),
            "{html}"
        );
        assert!(
            html.contains("</span>\n\n<span class=\"h-keyword\">let</span>"),
            "{html}"
        );
        assert!(html.ends_with("</code></pre>\n"), "{html}");
    }

    #[test]
    fn only_a_file_of_the_project_is_within_it_by_its_path_from_there() {
        let folder = scratch::made("map-within");
        let project = folder.join("shop");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("src/cart.ts"), "").unwrap();
        std::fs::write(folder.join("secret.ts"), "").unwrap();
        std::os::unix::fs::symlink(folder.join("secret.ts"), project.join("out.ts")).unwrap();
        std::os::unix::fs::symlink(project.join("src"), project.join("link")).unwrap();

        let cart = project.join("src/cart.ts");
        assert_eq!(within(&project, &cart), Some(cart.clone()));
        assert_eq!(
            within(&project, &project.join("link/cart.ts")),
            Some(cart.clone())
        );
        for outside in [
            folder.join("secret.ts"),
            project.join("../secret.ts"),
            project.join("out.ts"),
            project.join("src"),
            project.join("src/gone.ts"),
            PathBuf::from("src/cart.ts"),
        ] {
            assert_eq!(within(&project, &outside), None, "{}", outside.display());
        }

        assert_eq!(
            place_of(&project, &cart, 4),
            json!({ "path": cart, "file": "src/cart.ts", "line": 5 })
        );
        let secret = folder.join("secret.ts");
        assert_eq!(
            place_of(&project, &secret, 0),
            json!({ "path": secret, "file": null, "line": 1 })
        );
    }
}
