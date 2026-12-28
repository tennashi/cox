//! What the human selected in a page, as they read it rather than as the
//! page's markup has it. A formula drawn by `KaTeX` or `MathJax` is in the
//! page twice or more, as what is drawn and as what a screen reader is
//! told, so the text CEF says is selected has it doubled, a token to a
//! line. `selection.js` reads the selection from the page instead, in the
//! stage's world of it (see [`crate::input::keyboard`]), as a tree in which a
//! formula is one [`Node::Math`] holding its TeX. This module writes the
//! tree out as plain text ([`plain`]) and as Markdown ([`markdown`]).

use serde::Deserialize;
use serde_json::Value;

use super::SharedRef;

/// What reads the selection in the page: `selection.js`.
const SCRIPT: &str = include_str!("selection.js");

/// The text selected in a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The text alone, with each formula once, on one line.
    pub plain: String,
    /// The same as Markdown, its code, lists, links and formulas marked.
    /// `None` when the page's own selection could not be read, as in a
    /// field or a frame of another origin: `plain` is then the text as
    /// CEF says it.
    pub markdown: Option<String>,
}

impl Selection {
    /// The selection CEF says is `raw`, which the page's script read as
    /// `read`, if it did.
    fn of(raw: String, read: Option<Value>) -> Self {
        let nodes = read
            .and_then(|read| serde_json::from_value::<Vec<Item>>(read).ok())
            .and_then(tree);
        match nodes.map(|nodes| (plain(&nodes), markdown(&nodes))) {
            Some((plain, markdown)) if !plain.is_empty() => Self {
                plain,
                markdown: Some(markdown),
            },
            _ => Self {
                plain: raw,
                markdown: None,
            },
        }
    }
}

/// Reads what is selected in the page, which CEF says is `raw`, and hands
/// it to `reply`, on CEF's UI thread.
pub(super) fn read(
    shared: &SharedRef,
    raw: String,
    reply: impl FnOnce(Selection) + Send + 'static,
) {
    let line = "coxSelection.read()".to_owned();
    crate::input::keyboard::evaluate(shared, SCRIPT, line, move |read| {
        reply(Selection::of(raw, read));
    });
}

/// A part of what is selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// Text, its runs of space already one space each unless the page
    /// keeps them, as in a `pre`.
    Text(String),
    /// A formula: its TeX where the page has it, or else the text of its
    /// `MathML`. `display` when it is set on lines of its own.
    Math {
        source: String,
        display: bool,
    },
    Element(Element),
}

/// An element of the page, with what of it is selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub tag: Tag,
    /// Whether the page lays it out as a block, on lines of its own.
    pub block: bool,
    /// Where a link goes, as an absolute address.
    pub href: Option<String>,
    /// The number of an item of a numbered list.
    pub ordinal: Option<u32>,
    /// The language of a `pre`'s code, when its class names one.
    pub language: Option<String>,
    pub children: Vec<Node>,
}

/// What an element is, as far as writing it out goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Code,
    Pre,
    Strong,
    Emphasis,
    Link,
    Item,
    List,
    Heading(u8),
    Quote,
    Paragraph,
    Break,
    Cell,
    Other,
}

impl Tag {
    fn named(name: &str) -> Self {
        match name {
            "code" | "kbd" | "samp" | "tt" => Self::Code,
            "pre" => Self::Pre,
            "strong" | "b" => Self::Strong,
            "em" | "i" => Self::Emphasis,
            "a" => Self::Link,
            "li" => Self::Item,
            "ul" | "ol" | "menu" => Self::List,
            "h1" => Self::Heading(1),
            "h2" => Self::Heading(2),
            "h3" => Self::Heading(3),
            "h4" => Self::Heading(4),
            "h5" => Self::Heading(5),
            "h6" => Self::Heading(6),
            "blockquote" => Self::Quote,
            "p" => Self::Paragraph,
            "br" => Self::Break,
            "td" | "th" => Self::Cell,
            _ => Self::Other,
        }
    }
}

/// One of the list the script answers with. The list is flat, an element
/// being what is between its `open` and its `close`: CEF's answer is
/// parsed as JSON no deeper than 128, which a page's elements, each inside
/// the other, would pass.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Item {
    Text(String),
    Math {
        source: String,
        #[serde(default)]
        display: bool,
    },
    Open(Head),
    Close,
}

/// An element as the script tells it, before what it holds.
#[derive(Deserialize)]
struct Head {
    tag: String,
    #[serde(default)]
    block: bool,
    href: Option<String>,
    ordinal: Option<u32>,
    language: Option<String>,
}

/// The tree `items` list, unless an element of theirs does not close, or
/// closes unopened.
fn tree(items: Vec<Item>) -> Option<Vec<Node>> {
    let mut open: Vec<(Head, Vec<Node>)> = Vec::new();
    let mut top = Vec::new();
    for item in items {
        let node = match item {
            Item::Text(text) => Node::Text(text),
            Item::Math { source, display } => Node::Math { source, display },
            Item::Open(head) => {
                open.push((head, Vec::new()));
                continue;
            }
            Item::Close => {
                let (head, children) = open.pop()?;
                Node::Element(Element {
                    tag: Tag::named(&head.tag),
                    block: head.block,
                    href: head.href,
                    ordinal: head.ordinal,
                    language: head.language,
                    children,
                })
            }
        };
        open.last_mut()
            .map_or(&mut top, |(_, children)| children)
            .push(node);
    }
    open.is_empty().then_some(top)
}

/// `nodes` as text alone: each block on lines of its own, each formula
/// once, on one line.
#[must_use]
pub fn plain(nodes: &[Node]) -> String {
    Writer::wrote(Style::Plain, nodes)
}

/// `nodes` as Markdown: code, bold, emphasis, lists, headings and links
/// marked, and each formula as code, which keeps its TeX as it is.
#[must_use]
pub fn markdown(nodes: &[Node]) -> String {
    Writer::wrote(Style::Markdown, nodes)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Plain,
    Markdown,
}

/// The break owed before what is written next.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    #[default]
    None,
    Line,
    Paragraph,
}

/// What is owed between two things on a line.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Owed {
    #[default]
    Nothing,
    Space,
    /// The gap between two cells of a table's row.
    Cell,
}

/// What each line starts with inside a block of Markdown, as a list's
/// item or a quote.
struct Prefix {
    /// What the block's first line starts with instead, as an item's
    /// mark, until that line is written.
    first: Option<String>,
    rest: String,
    /// Whether a line of the block is written: an empty line before its
    /// first is not the block's.
    begun: bool,
}

/// Writes nodes out. Breaks, spaces and opening marks are owed until
/// something is written after them, so that none is written around
/// nothing, or at an end.
struct Writer {
    style: Style,
    out: String,
    started: bool,
    gap: Gap,
    owed: Owed,
    /// The marks opened with nothing written in them yet.
    opening: Vec<&'static str>,
    /// The marks being written in, opened or owed.
    inside: Vec<&'static str>,
    prefixes: Vec<Prefix>,
    /// How many list items this is inside.
    items: usize,
}

impl Writer {
    fn wrote(style: Style, nodes: &[Node]) -> String {
        let mut writer = Self {
            style,
            out: String::new(),
            started: false,
            gap: Gap::None,
            owed: Owed::Nothing,
            opening: Vec::new(),
            inside: Vec::new(),
            prefixes: Vec::new(),
            items: 0,
        };
        writer.nodes(nodes);
        writer.out
    }

    fn marks(&self) -> bool {
        self.style == Style::Markdown
    }

    fn gap(&mut self, gap: Gap) {
        self.gap = self.gap.max(gap);
    }

    fn owe(&mut self, owed: Owed) {
        self.owed = self.owed.max(owed);
    }

    /// Writes what is owed, before something is written, and says whether
    /// that starts a line.
    fn ready(&mut self) -> bool {
        let begins = !self.started || self.gap != Gap::None;
        if self.started {
            match (self.gap, self.owed) {
                (Gap::None, Owed::Nothing) => {}
                (Gap::None, Owed::Space) => self.out.push(' '),
                (Gap::None, Owed::Cell) => {
                    self.out.push_str(if self.marks() { " | " } else { "\t" });
                }
                (Gap::Line, _) => self.out.push('\n'),
                (Gap::Paragraph, _) => {
                    let begun = self.prefixes.iter().filter(|prefix| prefix.begun);
                    let blank: String = begun.map(|prefix| &*prefix.rest).collect();
                    self.out.push('\n');
                    self.out.push_str(blank.trim_end());
                    self.out.push('\n');
                }
            }
        }
        if begins {
            for prefix in &mut self.prefixes {
                prefix.begun = true;
                match prefix.first.take() {
                    Some(first) => self.out.push_str(&first),
                    None => self.out.push_str(&prefix.rest),
                }
            }
        }
        self.started = true;
        self.gap = Gap::None;
        self.owed = Owed::Nothing;
        for mark in self.opening.drain(..) {
            self.out.push_str(mark);
        }
        begins
    }

    /// Writes `text` as it is.
    fn raw(&mut self, text: &str) {
        self.ready();
        self.out.push_str(text);
    }

    /// Writes `text` as prose: its spaces one each, and in Markdown what
    /// would be read as a mark escaped. A line break left in it is one
    /// the page keeps.
    fn text(&mut self, text: &str) {
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                self.gap(Gap::Line);
            }
            for (index, word) in line.split([' ', '\t', '\r', '\x0c']).enumerate() {
                if index > 0 {
                    self.owe(Owed::Space);
                }
                if word.is_empty() {
                    continue;
                }
                let begins = self.ready();
                if self.marks() {
                    escape(word, begins, &mut self.out);
                } else {
                    self.out.push_str(word);
                }
            }
        }
    }

    fn nodes(&mut self, nodes: &[Node]) {
        for node in nodes {
            match node {
                Node::Text(text) => self.text(text),
                Node::Math { source, display } => self.math(source, *display),
                Node::Element(element) => self.element(element),
            }
        }
    }

    fn math(&mut self, source: &str, display: bool) {
        let source = source.split_whitespace().collect::<Vec<_>>().join(" ");
        if source.is_empty() {
            return;
        }
        let gap = if display { Gap::Paragraph } else { Gap::None };
        self.gap(gap);
        if self.marks() {
            self.raw(&code_span(&source));
        } else {
            self.raw(&source);
        }
        self.gap(gap);
    }

    fn element(&mut self, element: &Element) {
        match element.tag {
            Tag::Break => self.gap(Gap::Line),
            Tag::Pre => self.fenced(element),
            Tag::Code if element.block => self.fenced(element),
            Tag::Code => self.code(element),
            Tag::Strong => self.marked("**", "**", element),
            Tag::Emphasis => self.marked("*", "*", element),
            Tag::Link => match element.href.as_deref().filter(|href| follows(href)) {
                Some(href) => self.marked("[", &format!("]({})", destination(href)), element),
                None => self.flow(element),
            },
            Tag::Heading(level) => {
                let mark = format!("{} ", "#".repeat(level.into()));
                self.block(Gap::Paragraph, Some((Some(mark), String::new())), element);
            }
            Tag::Quote => self.block(Gap::Paragraph, Some((None, "> ".to_owned())), element),
            Tag::Item => {
                let mark = element
                    .ordinal
                    .map_or_else(|| "- ".to_owned(), |ordinal| format!("{ordinal}. "));
                let under = " ".repeat(mark.len());
                self.items += 1;
                self.block(Gap::Line, Some((Some(mark), under)), element);
                self.items -= 1;
            }
            Tag::List if self.items > 0 => self.block(Gap::Line, None, element),
            Tag::List | Tag::Paragraph => self.block(Gap::Paragraph, None, element),
            Tag::Cell => {
                self.nodes(&element.children);
                self.owe(Owed::Cell);
            }
            Tag::Other => self.flow(element),
        }
    }

    /// An element that marks nothing: what it holds, on lines of its own
    /// when the page lays it out as a block.
    fn flow(&mut self, element: &Element) {
        if !element.block {
            return self.nodes(&element.children);
        }
        // Two lines of one paragraph of Markdown are drawn as one.
        let gap = if self.marks() {
            Gap::Paragraph
        } else {
            Gap::Line
        };
        self.block(gap, None, element);
    }

    /// What `element` holds, `gap` apart from what is around it, each of
    /// its lines of Markdown after the second of `prefix`, and its first
    /// after the first of it, when it has one.
    fn block(&mut self, gap: Gap, prefix: Option<(Option<String>, String)>, element: &Element) {
        self.gap(gap);
        let prefix = prefix.filter(|_| self.marks());
        let prefixed = prefix.is_some();
        if let Some((first, rest)) = prefix {
            self.prefixes.push(Prefix {
                first,
                rest,
                begun: false,
            });
        }
        self.nodes(&element.children);
        if prefixed {
            self.prefixes.pop();
        }
        self.gap(gap);
    }

    /// What `element` holds between `open` and `close`, in Markdown,
    /// unless that is nothing, or blocks, which a mark does not span.
    fn marked(&mut self, open: &'static str, close: &str, element: &Element) {
        if !self.marks() || self.inside.contains(&open) || holds_block(&element.children) {
            return self.flow(element);
        }
        self.inside.push(open);
        self.opening.push(open);
        self.nodes(&element.children);
        self.inside.pop();
        // Still owed: nothing was written in it.
        if self.opening.pop().is_none() {
            self.out.push_str(close);
        }
    }

    /// Code on a line with other things.
    fn code(&mut self, element: &Element) {
        let code = flat(&element.children).replace('\n', " ");
        let inner = code.trim();
        if code.starts_with(' ') {
            self.owe(Owed::Space);
        }
        if !inner.is_empty() {
            if self.marks() {
                self.raw(&code_span(inner));
            } else {
                self.raw(inner);
            }
        }
        if code.ends_with(' ') {
            self.owe(Owed::Space);
        }
    }

    /// Code on lines of its own, as the page has them.
    fn fenced(&mut self, element: &Element) {
        let code = flat(&element.children);
        let code = code.trim_matches('\n');
        if code.trim().is_empty() {
            return;
        }
        let fence = "`".repeat(longest_run(code).max(2) + 1);
        self.gap(Gap::Paragraph);
        if self.marks() {
            self.raw(&format!(
                "{fence}{}",
                element.language.as_deref().unwrap_or_default()
            ));
            self.gap(Gap::Line);
        }
        for line in code.split('\n') {
            self.raw(line);
            if line.is_empty() {
                // A prefix's space at the end of an empty line.
                let written = self.out.trim_end_matches(' ').len();
                self.out.truncate(written);
            }
            self.gap(Gap::Line);
        }
        if self.marks() {
            self.raw(&fence);
        }
        self.gap(Gap::Paragraph);
    }
}

/// Whether `nodes` hold something set on lines of its own.
fn holds_block(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Text(_) => false,
        Node::Math { display, .. } => *display,
        Node::Element(element) => element.block || holds_block(&element.children),
    })
}

/// The text of `nodes` as the page has it, for code: nothing marked,
/// nothing escaped, a block of it on lines of its own.
fn flat(nodes: &[Node]) -> String {
    fn add(nodes: &[Node], out: &mut String) {
        for node in nodes {
            match node {
                Node::Text(text) => out.push_str(text),
                Node::Math { source, .. } => out.push_str(source),
                Node::Element(element) if element.tag == Tag::Break => out.push('\n'),
                Node::Element(element) => {
                    let apart = |out: &mut String| {
                        if element.block && !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                    };
                    apart(out);
                    add(&element.children, out);
                    apart(out);
                }
            }
        }
    }
    let mut out = String::new();
    add(nodes, &mut out);
    out
}

/// How many backticks the longest run of them in `text` has.
fn longest_run(text: &str) -> usize {
    text.split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
}

/// `code` as code on a line of Markdown: between more backticks than it
/// has in a row anywhere, and apart from them where it would be read as
/// part of them, or lose a space.
fn code_span(code: &str) -> String {
    let fence = "`".repeat(longest_run(code) + 1);
    let edge = |edge: Option<char>| edge.is_some_and(|edge| edge == '`');
    let spaced = code.starts_with(' ') && code.ends_with(' ');
    let pad = if edge(code.chars().next()) || edge(code.chars().last()) || spaced {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{code}{pad}{fence}")
}

/// Whether a link to `href` goes anywhere a reader could follow.
fn follows(href: &str) -> bool {
    let scheme = href.split(':').next().unwrap_or_default();
    !href.is_empty() && !scheme.eq_ignore_ascii_case("javascript")
}

/// `href` as where a link of Markdown goes, which ends at a space or a
/// closing bracket.
fn destination(href: &str) -> String {
    href.replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
}

/// Adds `word`, a word of prose, to `out`, with what Markdown would read
/// as a mark escaped: `begins` when it is the first of its line, where a
/// heading, a list, a quote, a rule or a fence would start.
fn escape(word: &str, begins: bool, out: &mut String) {
    if begins {
        let all = |mark: char| word.chars().all(|character| character == mark);
        let digits = word.trim_end_matches(['.', ')']);
        let numbered = digits.len() + 1 == word.len()
            && !digits.is_empty()
            && digits.bytes().all(|digit| digit.is_ascii_digit());
        if numbered {
            out.push_str(digits);
            out.push('\\');
            out.push_str(&word[digits.len()..]);
            return;
        }
        if all('#') || all('-') || all('+') || all('=') || word.starts_with(['>', '~']) {
            out.push('\\');
        }
    }
    let characters: Vec<char> = word.chars().collect();
    for (index, &character) in characters.iter().enumerate() {
        let beside = |index: Option<usize>| index.and_then(|index| characters.get(index)).copied();
        let before = beside(index.checked_sub(1));
        let after = beside(index.checked_add(1));
        let marks = match character {
            '\\' | '`' | '*' | '[' | ']' => true,
            // Inside a word it is a name's, as in `snake_case`.
            '_' => ![before, after]
                .iter()
                .all(|beside| beside.is_some_and(char::is_alphanumeric)),
            // Where a tag or an address between brackets would start.
            '<' => after.is_some_and(|after| after.is_alphabetic() || "/!?".contains(after)),
            _ => false,
        };
        if marks {
            out.push('\\');
        }
        out.push(character);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Element, Node, Selection, Tag, markdown, plain};

    fn text(text: &str) -> Node {
        Node::Text(text.to_owned())
    }

    fn math(source: &str) -> Node {
        Node::Math {
            source: source.to_owned(),
            display: false,
        }
    }

    fn element(tag: Tag, block: bool, children: Vec<Node>) -> Element {
        Element {
            tag,
            block,
            href: None,
            ordinal: None,
            language: None,
            children,
        }
    }

    fn inline(tag: Tag, children: Vec<Node>) -> Node {
        Node::Element(element(tag, false, children))
    }

    fn block(tag: Tag, children: Vec<Node>) -> Node {
        Node::Element(element(tag, true, children))
    }

    fn item(ordinal: Option<u32>, children: Vec<Node>) -> Node {
        Node::Element(Element {
            ordinal,
            ..element(Tag::Item, true, children)
        })
    }

    fn link(href: &str, children: Vec<Node>) -> Node {
        Node::Element(Element {
            href: Some(href.to_owned()),
            ..element(Tag::Link, false, children)
        })
    }

    #[test]
    fn a_formula_is_its_tex_once_on_the_line_it_is_in() {
        let nodes = [text("We show "), math("37x+q=37x+q"), text(" by rfl.")];
        assert_eq!(plain(&nodes), "We show 37x+q=37x+q by rfl.");
        assert_eq!(markdown(&nodes), "We show `37x+q=37x+q` by rfl.");
    }

    #[test]
    fn a_formula_set_apart_is_a_paragraph_of_its_own() {
        let display = Node::Math {
            source: "\\begin{aligned}\n  a &= b \\\\\n  c &= d\n\\end{aligned}".to_owned(),
            display: true,
        };
        let nodes = [block(
            Tag::Paragraph,
            vec![text("Then "), display, text(" holds.")],
        )];
        let tex = r"\begin{aligned} a &= b \\ c &= d \end{aligned}";
        assert_eq!(plain(&nodes), format!("Then\n\n{tex}\n\nholds."));
        assert_eq!(markdown(&nodes), format!("Then\n\n`{tex}`\n\nholds."));
    }

    #[test]
    fn a_formula_with_no_tex_is_the_text_the_script_joined() {
        let nodes = [text("so "), math("x+y=y+x"), text(".")];
        assert_eq!(plain(&nodes), "so x+y=y+x.");
        assert_eq!(markdown(&nodes), "so `x+y=y+x`.");
    }

    #[test]
    fn code_bold_and_emphasis_are_marked_in_markdown_alone() {
        let nodes = [
            text("Use "),
            inline(Tag::Code, vec![text("rw [h]")]),
            text(" and "),
            inline(Tag::Strong, vec![text("not ")]),
            inline(Tag::Emphasis, vec![text(" simp")]),
            text("."),
        ];
        assert_eq!(plain(&nodes), "Use rw [h] and not simp.");
        assert_eq!(markdown(&nodes), "Use `rw [h]` and **not** *simp*.");
    }

    #[test]
    fn a_mark_around_nothing_or_around_blocks_is_not_written() {
        let nodes = [
            text("a"),
            inline(Tag::Strong, vec![text(" ")]),
            text("b"),
            inline(
                Tag::Strong,
                vec![block(Tag::Paragraph, vec![text("c")]), text("d")],
            ),
        ];
        assert_eq!(markdown(&nodes), "a b\n\nc\n\nd");
    }

    #[test]
    fn code_is_fenced_past_the_backticks_it_holds() {
        let span = [inline(Tag::Code, vec![text("a ``b`` c`")])];
        assert_eq!(markdown(&span), "``` a ``b`` c` ```");
        assert_eq!(plain(&span), "a ``b`` c`");

        let pre = [Node::Element(Element {
            language: Some("lean".to_owned()),
            ..element(
                Tag::Pre,
                true,
                vec![inline(Tag::Code, vec![text("rfl\n\n```\n  done\n")])],
            )
        })];
        assert_eq!(markdown(&pre), "````lean\nrfl\n\n```\n  done\n````");
        assert_eq!(plain(&pre), "rfl\n\n```\n  done");
    }

    #[test]
    fn nothing_is_escaped_in_code_or_a_formula() {
        let nodes = [
            inline(Tag::Code, vec![text("a_b * [c]")]),
            text(" "),
            math("a_1 * b_2"),
        ];
        assert_eq!(markdown(&nodes), "`a_b * [c]` `a_1 * b_2`");
    }

    #[test]
    fn prose_that_would_read_as_a_mark_is_escaped() {
        let nodes = [block(
            Tag::Paragraph,
            vec![text(
                r"2 * 3 is *not* a_b nor _c_, see [1] and `x` or C:\dir, a < b but <b>.",
            )],
        )];
        assert_eq!(
            markdown(&nodes),
            r"2 \* 3 is \*not\* a_b nor \_c\_, see \[1\] and \`x\` or C:\\dir, a < b but \<b>."
        );
        assert_eq!(
            plain(&nodes),
            r"2 * 3 is *not* a_b nor _c_, see [1] and `x` or C:\dir, a < b but <b>."
        );
    }

    #[test]
    fn what_would_start_a_block_is_escaped_at_the_start_of_a_line_alone() {
        let line = |words: &str| markdown(&[block(Tag::Paragraph, vec![text(words)])]);
        assert_eq!(line("# is - a + 1. mark >"), r"\# is - a + 1. mark >");
        assert_eq!(line("- no"), r"\- no");
        assert_eq!(line("+ no"), r"\+ no");
        assert_eq!(line("12. no"), r"12\. no");
        assert_eq!(line("3) no"), r"3\) no");
        assert_eq!(line("> no"), r"\> no");
        assert_eq!(line("--- no"), r"\--- no");
        assert_eq!(line("3.14 is fine"), "3.14 is fine");
        assert_eq!(line("#hash is fine"), "#hash is fine");
    }

    #[test]
    fn list_items_are_marked_and_nested_ones_set_in() {
        let nodes = [
            block(Tag::Paragraph, vec![text("Steps:")]),
            block(
                Tag::List,
                vec![
                    item(Some(1), vec![text("first")]),
                    item(
                        Some(2),
                        vec![
                            text("second "),
                            block(
                                Tag::List,
                                vec![
                                    item(None, vec![text("inner "), math("x^2")]),
                                    item(None, vec![text("other")]),
                                ],
                            ),
                        ],
                    ),
                    item(Some(3), vec![text("third")]),
                ],
            ),
            block(Tag::Paragraph, vec![text("Done.")]),
        ];
        assert_eq!(
            markdown(&nodes),
            "Steps:\n\n1. first\n2. second\n   - inner `x^2`\n   - other\n3. third\n\nDone."
        );
        assert_eq!(
            plain(&nodes),
            "Steps:\n\nfirst\nsecond\ninner x^2\nother\nthird\n\nDone."
        );
    }

    #[test]
    fn a_paragraph_under_an_item_stays_under_it() {
        let nodes = [block(
            Tag::List,
            vec![item(
                None,
                vec![
                    block(Tag::Paragraph, vec![text("one")]),
                    block(Tag::Pre, vec![text("a\n\nb")]),
                ],
            )],
        )];
        assert_eq!(markdown(&nodes), "- one\n\n  ```\n  a\n\n  b\n  ```");
    }

    #[test]
    fn headings_and_quotes_are_marked() {
        let nodes = [
            block(Tag::Heading(2), vec![text("Addition World")]),
            block(
                Tag::Quote,
                vec![
                    block(Tag::Paragraph, vec![text("one")]),
                    block(Tag::Paragraph, vec![text("two")]),
                ],
            ),
        ];
        assert_eq!(markdown(&nodes), "## Addition World\n\n> one\n>\n> two");
        assert_eq!(plain(&nodes), "Addition World\n\none\n\ntwo");
    }

    #[test]
    fn a_link_goes_where_the_page_says_and_one_that_goes_nowhere_is_its_text() {
        let nodes = [
            text("See "),
            link(
                "https://example.com/a (b)",
                vec![text("the "), inline(Tag::Code, vec![text("docs")])],
            ),
            text(", "),
            link("javascript:void(0)", vec![text("here")]),
            text("."),
        ];
        assert_eq!(
            markdown(&nodes),
            "See [the `docs`](https://example.com/a%20%28b%29), here."
        );
        assert_eq!(plain(&nodes), "See the docs, here.");
    }

    #[test]
    fn blocks_breaks_and_cells_are_apart() {
        let row = |cells: [&str; 2]| {
            block(
                Tag::Other,
                cells
                    .iter()
                    .map(|cell| inline(Tag::Cell, vec![text(cell)]))
                    .collect(),
            )
        };
        let nodes = [
            block(Tag::Other, vec![text(" one "), inline(Tag::Break, vec![])]),
            block(Tag::Other, vec![text("two"), inline(Tag::Break, vec![])]),
            text("three\nfour"),
            row(["a", "b"]),
            row(["c", "d"]),
        ];
        assert_eq!(plain(&nodes), "one\ntwo\nthree\nfour\na\tb\nc\td");
        assert_eq!(
            markdown(&nodes),
            "one\n\ntwo\n\nthree\nfour\n\na | b\n\nc | d"
        );
    }

    fn read(raw: &str, read: Option<Value>) -> Selection {
        Selection::of(raw.to_owned(), read)
    }

    #[test]
    fn what_the_script_lists_is_the_selection() {
        let listed = json!([
            {"open": {"tag": "p", "block": true}},
            {"text": "Now "},
            {"math": {"source": "37x+q=37x+q", "display": false}},
            {"text": " and "},
            {"open": {"tag": "a", "block": false, "href": "https://example.com/"}},
            {"open": {"tag": "b", "block": false}},
            {"text": "more"},
            "close",
            "close",
            "close",
            {"open": {"tag": "ol", "block": true}},
            {"open": {"tag": "li", "block": true, "ordinal": 4}},
            {"text": "last"},
            "close",
            "close",
            {"open": {"tag": "pre", "block": true, "language": "lean"}},
            {"text": "rfl"},
            "close",
        ]);
        assert_eq!(
            read(
                "Now 37\n\u{1d465}\n+\n\u{1d45e}\n=37x+q and more",
                Some(listed)
            ),
            Selection {
                plain: "Now 37x+q=37x+q and more\n\nlast\n\nrfl".to_owned(),
                markdown: Some(
                    "Now `37x+q=37x+q` and [**more**](https://example.com/)\n\n4. last\n\n\
                     ```lean\nrfl\n```"
                        .to_owned()
                ),
            }
        );
    }

    #[test]
    fn a_selection_the_script_did_not_read_is_what_cef_says() {
        let raw = Selection {
            plain: "in a field".to_owned(),
            markdown: None,
        };
        assert_eq!(read("in a field", None), raw);
        assert_eq!(read("in a field", Some(Value::Null)), raw);
        assert_eq!(read("in a field", Some(json!([]))), raw);
        assert_eq!(read("in a field", Some(json!([{"text": "  "}]))), raw);
        assert_eq!(
            read("in a field", Some(json!([{"text": "a"}, "close"]))),
            raw
        );
        let open = json!([{"open": {"tag": "p", "block": true}}, {"text": "a"}]);
        assert_eq!(read("in a field", Some(open)), raw);
        assert_eq!(read("in a field", Some(json!([{"shout": "a"}]))), raw);
    }

    #[test]
    fn a_page_as_deep_as_pages_get_is_read() {
        let mut listed = Vec::new();
        for _ in 0..500 {
            listed.push(json!({"open": {"tag": "div", "block": true}}));
        }
        listed.push(json!({"text": "deep"}));
        listed.extend((0..500).map(|_| json!("close")));
        assert_eq!(read("deep", Some(Value::Array(listed))).plain, "deep");
    }
}
