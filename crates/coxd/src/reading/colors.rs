//! The colors of code that is read outside a code tab of the window: on
//! the pages of the stage and of the phone, and in what changed. Every
//! one of them has its colors from here, by the syntax the editor knows
//! (see [`cox_editor::syntax`]), so that code reads alike wherever it is.
//!
//! A page is told the colors of a line as `[[from, to, "keyword"], ...]`:
//! the stretches that are something, in order, each as the columns it
//! starts and ends at, in UTF-16 units, as a page counts a string, and
//! what it is, by [`Highlight::name`]. The colors of some lines are an
//! array beside the lines, and there are none where the editor does not
//! know the language, or for a text of more than [`MOST`] bytes. A line is
//! colored as far as [`LINE_LENGTH`], as a code tab colors it.

use std::ops::Range;
use std::path::Path;

use cox_editor::buffer::Buffer;
use cox_editor::language::{Highlight, Language};
use cox_editor::line::LINE_LENGTH;
use cox_editor::syntax::Syntax;
use cox_editor::words;
use cox_git::changes::Kind;
use serde::Serialize;

/// The most bytes of a text a page is told the colors of, which are read
/// from all of it.
pub const MOST: usize = 512 * 1024;

/// A stretch of a line, as a page is told it: the columns it starts and
/// ends at, and what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Span(pub usize, pub usize, pub &'static str);

/// The colors of a line, as a page is told them.
pub type Line = Vec<Span>;

/// The colors of each line of `text`, written in `language`: of what each
/// `\n` ends, and of what is after the last.
#[must_use]
pub fn of_text(language: Option<&'static Language>, text: &str) -> Option<Vec<Line>> {
    of_lines(language, text, 0..=text.matches('\n').count())
}

/// The colors of `lines` of `text`, from 0, written in `language`: by the
/// syntax of all of the text, in which a method is in its type.
#[must_use]
pub fn of_lines(
    language: Option<&'static Language>,
    text: &str,
    lines: impl IntoIterator<Item = usize>,
) -> Option<Vec<Line>> {
    let language = language.filter(|_| text.len() <= MOST)?;
    let buffer = Buffer::new(text);
    let syntax = Syntax::parse(language, &buffer, None)?;
    let of = |at| {
        let spans = syntax.highlights(&buffer, at, LINE_LENGTH);
        told(&buffer.line(at), &spans)
    };
    Some(lines.into_iter().map(of).collect())
}

/// What a page is told of the lines of a change beside them: nothing for
/// a change of more than [`MOST`] bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Change {
    /// The colors of each line, of a file in a language the editor knows.
    pub colors: Option<Vec<Line>>,
    /// The words that changed within each line (see [`words`]), each as the
    /// columns it starts and ends at.
    pub words: Option<Vec<Vec<(usize, usize)>>>,
}

/// What a page is told beside `lines`, those of a change to the file at
/// `path`, each its kind and its text.
#[must_use]
pub fn of_change(path: &Path, lines: &[(Kind, &str)]) -> Change {
    if lines.iter().map(|(_, text)| text.len()).sum::<usize>() > MOST {
        return Change::default();
    }
    let colors = Language::of_path(path).map(|language| {
        let spans = of_sides(language, lines, LINE_LENGTH);
        let lines = lines.iter().zip(&spans);
        lines.map(|((_, line), spans)| told(line, spans)).collect()
    });
    let changed = words::within(lines);
    let words = lines.iter().zip(&changed).map(|((_, line), changed)| {
        let mut columns = Columns::of(line);
        let changed = changed.iter();
        changed
            .map(|word| (columns.at(word.start), columns.at(word.end)))
            .collect()
    });
    Change {
        colors,
        words: Some(words.collect()),
    }
}

/// What the stretches of a line are, as bytes of it.
type Spans = Vec<(Range<usize>, Highlight)>;

/// How a line of a change is drawn, as bytes of it: what its syntax says
/// of it, and, for a line the change replaced, or one it put in another's
/// place, the words it changed (see [`words`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub syntax: Spans,
    pub changed: Vec<Range<usize>>,
}

/// How each of `lines` is drawn, those of a change to the file at `path`,
/// each its kind and its text, for what draws them by their bytes.
#[must_use]
pub fn looks(path: &Path, lines: &[(Kind, &str)]) -> Vec<Look> {
    let syntax = match Language::of_path(path) {
        Some(language) => of_sides(language, lines, usize::MAX),
        None => vec![Spans::new(); lines.len()],
    };
    let looks = syntax.into_iter().zip(words::within(lines));
    looks
        .map(|(syntax, changed)| Look { syntax, changed })
        .collect()
}

/// What the syntax of `language` says of the first `most` bytes of each of
/// `lines`, those of a change: the lines as they were, and those as they
/// are, each parsed as one text, so that a line is read with those around
/// it.
fn of_sides(language: &'static Language, lines: &[(Kind, &str)], most: usize) -> Vec<Spans> {
    // Each side's text, and where each line is in it: on the side it is
    // drawn from, as it is now for a line that is as it was.
    let (mut old, mut new) = (String::new(), String::new());
    let (mut old_count, mut new_count) = (0, 0);
    let mut sides = Vec::with_capacity(lines.len());
    for (kind, text) in lines {
        let add = |side: &mut String, count: &mut usize| {
            side.push_str(text);
            side.push('\n');
            *count += 1;
            *count - 1
        };
        sides.push(match kind {
            Kind::Stretch => None,
            Kind::Removed => Some((false, add(&mut old, &mut old_count))),
            Kind::Added => Some((true, add(&mut new, &mut new_count))),
            Kind::Same => {
                add(&mut old, &mut old_count);
                Some((true, add(&mut new, &mut new_count)))
            }
        });
    }
    let parsed = |text: &str| {
        let buffer = Buffer::new(text);
        let syntax = Syntax::parse(language, &buffer, None);
        (buffer, syntax)
    };
    let (old, new) = (parsed(&old), parsed(&new));
    let of = |side: Option<(bool, usize)>| {
        let (is_new, at) = side?;
        let (buffer, syntax) = if is_new { &new } else { &old };
        Some(syntax.as_ref()?.highlights(buffer, at, most))
    };
    sides
        .into_iter()
        .map(|side| of(side).unwrap_or_default())
        .collect()
}

/// `spans` of `line` as a page is told them.
fn told(line: &str, spans: &[(Range<usize>, Highlight)]) -> Line {
    let mut columns = Columns::of(line);
    let spans = spans.iter();
    spans
        .map(|(span, what)| Span(columns.at(span.start), columns.at(span.end), what.name()))
        .collect()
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn of_path(path: &str) -> Option<&'static Language> {
        Language::of_path(Path::new(path))
    }

    #[test]
    fn code_is_colored_in_its_place_by_columns_a_page_counts() {
        // The line alone is no code of the language.
        let method = "  /* \u{3042}\u{1f600} */ get size(): number {";
        let text = format!("class Cart {{\n{method}\n    return 1;\n  }}\n}}\n");
        let colors = of_lines(of_path("cart.ts"), &text, 1..3).unwrap();
        assert_eq!(colors.len(), 2);
        assert_eq!(json!(colors[0][0]), json!([2, 11, "comment"]));
        assert!(
            colors[0].contains(&Span(12, 15, "keyword")),
            "{:?}",
            colors[0]
        );
        assert!(colors[1].contains(&Span(4, 10, "keyword")));
    }

    #[test]
    fn each_line_of_a_text_is_told_the_last_one_too() {
        let of = |text: &str| of_text(of_path("a.rs"), text).unwrap();
        let comment = vec![Span(0, 4, "comment")];
        assert_eq!(of("// a\r\n\n// b"), [comment.clone(), vec![], comment]);
        assert_eq!(of("\n"), [vec![], vec![]]);
        assert_eq!(of(""), [vec![]]);
    }

    #[test]
    fn a_text_in_no_known_language_or_too_long_has_no_colors() {
        assert_eq!(of_text(of_path("a.unknown"), "let a = 1;"), None);
        let long = "// a\n".repeat(MOST / 5 + 1);
        assert_eq!(of_text(of_path("a.rs"), &long), None);
        let lines = [(Kind::Added, long.trim_end())];
        assert_eq!(of_change(Path::new("a.rs"), &lines), Change::default());
    }

    #[test]
    fn a_change_is_colored_by_the_side_each_line_is_of() {
        let lines = [
            (Kind::Stretch, "@@ fn a()"),
            (Kind::Same, "/*"),
            (Kind::Removed, "*/ let a = old;"),
            (Kind::Added, "let a = new;"),
            (Kind::Same, "*/"),
        ];
        let told = of_change(Path::new("a.rs"), &lines);
        let colors = told.colors.unwrap();
        assert_eq!(colors[0], []);
        // The comment ends on the line removed, and goes on where it went.
        assert_eq!(
            colors[2][..2],
            [Span(0, 2, "comment"), Span(3, 6, "keyword")]
        );
        assert_eq!(colors[3], [Span(0, 12, "comment")]);
        assert_eq!(colors[4], [Span(0, 2, "comment")]);
        let words = told.words.unwrap();
        assert_eq!(words.len(), lines.len());
        assert_eq!((&words[0], &words[1]), (&vec![], &vec![]));

        let unknown = of_change(Path::new("a.unknown"), &lines);
        assert_eq!((unknown.colors, unknown.words), (None, Some(words)));
    }

    #[test]
    fn the_words_a_change_replaced_are_told_by_columns_a_page_counts() {
        let lines = [
            (Kind::Removed, "say(\"\u{1f600}\", old, 1)"),
            (Kind::Added, "say(\"\u{1f600}\", new, 1)"),
        ];
        let told = of_change(Path::new("a.txt"), &lines);
        assert_eq!(told.words, Some(vec![vec![(10, 13)], vec![(10, 13)]]));
        let looks = looks(Path::new("a.txt"), &lines);
        assert_eq!(looks[0].changed.first(), Some(&(12..15)));
        assert_eq!(looks[0].syntax, []);
    }
}
