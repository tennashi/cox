//! A Quint text as the grammar of `tree-sitter-quint` reads it, and the
//! words at the leaves of its tree. All that is read of a specification
//! is read from here. Nothing runs it or checks that it is right: what
//! does not read as Quint is an `ERROR` of the tree, and the rest is as
//! it would be.

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use tree_sitter::{Node, Parser, Tree};

use super::files::MOST;

/// The texts parsed last, the newest first: as many as the files of one
/// specification at most. A page that is asked for every few seconds
/// reads its specification each time, and a parse takes some
/// milliseconds.
static PARSED: Mutex<VecDeque<Arc<Syntax>>> = Mutex::new(VecDeque::new());

/// A name, a number or a keyword; a string; or a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Word<'t> {
    pub text: &'t str,
    /// Where it begins in the text, and its line, from 1.
    pub at: usize,
    pub line: usize,
    pub is: Is,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Is {
    Name,
    Text,
    Mark,
}

/// A text, with its tree and its words.
#[derive(Debug)]
pub(super) struct Syntax {
    pub text: String,
    tree: Tree,
    /// Where each word is, with its line, from 1.
    words: Vec<(Range<usize>, usize)>,
}

impl PartialEq for Syntax {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Eq for Syntax {}

impl Syntax {
    pub fn of(text: &str) -> Arc<Self> {
        let parsed = || PARSED.lock().unwrap_or_else(PoisonError::into_inner);
        let known = {
            let mut parsed = parsed();
            let at = parsed.iter().position(|one| one.text == text);
            at.and_then(|at| parsed.remove(at))
        };
        let syntax = known.unwrap_or_else(|| Arc::new(Self::parse(text)));
        let mut parsed = parsed();
        parsed.push_front(syntax.clone());
        parsed.truncate(MOST);
        syntax
    }

    fn parse(text: &str) -> Self {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_quint::LANGUAGE.into())
            .expect("the grammar is made for this tree-sitter");
        let tree = parser.parse(text, None).expect("nothing stops the parser");
        // What the parser skips is in no leaf: it is told in words too, so
        // that a text that is no Quint is told whole.
        let skipped = |from: usize, to: usize, line: usize| {
            text[from..to].split_whitespace().map(move |word| {
                let at = word.as_ptr().addr() - text.as_ptr().addr();
                let line = line + text[from..at].matches('\n').count();
                (at..at + word.len(), line)
            })
        };
        let mut words = Vec::new();
        let (mut end, mut line) = (0, 1);
        let leaves = within(tree.root_node()).filter(|node| node.child_count() == 0);
        for leaf in leaves.filter(|node| !node.is_error()) {
            words.extend(skipped(end, leaf.start_byte(), line));
            if !leaf.is_extra() && !leaf.byte_range().is_empty() {
                words.push((leaf.byte_range(), leaf.start_position().row + 1));
            }
            (end, line) = (leaf.end_byte(), leaf.end_position().row + 1);
        }
        words.extend(skipped(end, text.len(), line));
        Self {
            text: text.to_owned(),
            tree,
            words,
        }
    }

    /// `text` where it is no whole module, and where it begins in what is
    /// parsed: an expression, what an `all { … }` or a record has in it,
    /// or a type.
    pub fn part(text: &str) -> (Self, usize) {
        let around = [
            ("val x = ", ""),
            ("val x = all { ", "}"),
            ("val x = { ", "}"),
            ("type x = ", ""),
        ];
        let mut all = around.into_iter().map(|(before, after)| {
            let before = format!("module m {{ {before}");
            (
                Self::parse(&format!("{before}{text}\n{after}}}")),
                before.len(),
            )
        });
        let first = all.next().expect("there are ways to read it");
        if !first.0.root().has_error() {
            return first;
        }
        let other = all.find(|(syntax, _)| !syntax.root().has_error());
        other.unwrap_or(first)
    }

    pub fn root(&self) -> Node<'_> {
        self.tree.root_node()
    }

    /// The innermost node that has all of `range`.
    pub fn node(&self, range: Range<usize>) -> Node<'_> {
        let found = self
            .root()
            .descendant_for_byte_range(range.start, range.end);
        found.unwrap_or_else(|| self.root())
    }

    pub fn text(&self, node: Node<'_>) -> &str {
        &self.text[node.byte_range()]
    }

    /// The words in `range`.
    pub fn words(&self, range: Range<usize>) -> Vec<Word<'_>> {
        let from = self.words.partition_point(|(at, _)| at.start < range.start);
        let words = self.words[from..].iter();
        let words = words.take_while(|(at, _)| at.end <= range.end);
        words
            .map(|(at, line)| {
                let text = &self.text[at.clone()];
                Word {
                    text,
                    at: at.start,
                    line: *line,
                    is: match text.chars().next() {
                        Some('"') => Is::Text,
                        Some(first) if first.is_alphanumeric() || first == '_' => Is::Name,
                        _ => Is::Mark,
                    },
                }
            })
            .collect()
    }
}

/// `node` and all that is in it, each before what it is made of.
pub(super) fn within(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = node.walk();
    let mut next = Some(node);
    std::iter::from_fn(move || {
        let node = next?;
        let mut more = cursor.goto_first_child();
        while !more {
            more = cursor.goto_next_sibling();
            if !more && !cursor.goto_parent() {
                break;
            }
        }
        next = more.then(|| cursor.node());
        Some(node)
    })
}

/// What `node` is made of, but for its marks, its keywords and comments.
pub(super) fn parts(node: Node<'_>) -> Vec<Node<'_>> {
    let all = node.named_children(&mut node.walk()).collect::<Vec<_>>();
    all.into_iter().filter(|one| !one.is_extra()).collect()
}

/// What `node` has as its `field`, each in turn.
pub(super) fn each<'t>(node: Node<'t>, field: &str) -> Vec<Node<'t>> {
    node.children_by_field_name(field, &mut node.walk())
        .collect()
}

/// The first of what `node` is made of that is a `kind`.
pub(super) fn first<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    node.children(&mut node.walk())
        .find(|one| one.kind() == kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(syntax: &Syntax, range: Range<usize>) -> Vec<(&str, usize)> {
        let words = syntax.words(range).into_iter();
        words.map(|word| (word.text, word.line)).collect()
    }

    #[test]
    fn a_text_is_told_in_words_without_its_comments() {
        let text = "module a { // one\n  val x = \"b c\" /* two */ != y\n}\n";
        let syntax = Syntax::of(text);
        let all = said(&syntax, 0..text.len());
        assert_eq!(
            all,
            [
                ("module", 1),
                ("a", 1),
                ("{", 1),
                ("val", 2),
                ("x", 2),
                ("=", 2),
                ("\"b c\"", 2),
                ("!=", 2),
                ("y", 2),
                ("}", 3),
            ]
        );
    }

    #[test]
    fn what_does_not_read_as_quint_is_told_in_words_too() {
        let text = "module a {\n  val x = ? $ 1\n  @\n  val y = 2\n}";
        let syntax = Syntax::of(text);
        let all: String = said(&syntax, 0..text.len())
            .iter()
            .map(|one| one.0)
            .collect();
        assert_eq!(all, text.split_whitespace().collect::<String>());
    }

    #[test]
    fn what_is_no_whole_module_is_read_as_what_it_may_be() {
        for (text, kind) in [
            ("a + 1", "binary_expression"),
            ("a > 0, b' = b", "all_expression"),
            ("...a, b: 1", "record_literal"),
            ("A | B(int)", "sum_type"),
        ] {
            let (syntax, at) = Syntax::part(text);
            assert!(!syntax.root().has_error(), "{text}");
            assert_eq!(syntax.node(at..at + text.len()).kind(), kind, "{text}");
        }
        let (syntax, at) = Syntax::part("a.exists(b =>");
        assert!(syntax.root().has_error());
        assert_eq!(said(&syntax, at..at + 6), [("a", 1), (".", 1)]);
    }

    #[test]
    fn a_text_is_parsed_once() {
        let text = "module parsed_once { }";
        assert!(Arc::ptr_eq(&Syntax::of(text), &Syntax::of(text)));
    }
}
