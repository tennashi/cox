//! `cargo xtask lint-english`: keeps the repository in English. Every
//! file Git tracks, or would, is written in the letters English is
//! written in, and so is its name. A test of how Cox takes another
//! language writes that language's characters as escapes, such as
//! `\u{3042}`, which say what the test is of and keep the file English.

use std::fs;
use std::path::Path;

use anyhow::bail;
use xshell::{Shell, cmd};

/// A character of a line that is not English.
#[derive(Debug, PartialEq, Eq)]
pub struct Foreign {
    pub line: usize,
    pub character: char,
}

/// Checks every file of the repository at `root`, and fails telling the
/// first character of each line that is not English.
pub fn run(sh: &Shell, root: &Path) -> anyhow::Result<()> {
    let _in_root = sh.push_dir(root);
    let listed = cmd!(sh, "git ls-files -z --cached --others --exclude-standard")
        .quiet()
        .read()?;
    let mut told = 0;
    for path in listed.split('\0').filter(|path| !path.is_empty()) {
        if let Some(character) = path.chars().find(|&character| foreign(character)) {
            println!("{path}: {}", says(character));
            told += 1;
        }
        // What is not text, as a picture, has no language, and a file
        // Git lists may be deleted and not yet staged.
        let Some(text) = fs::read(root.join(path))
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
        else {
            continue;
        };
        for found in check(&text) {
            println!("{path}:{}: {}", found.line, says(found.character));
            told += 1;
        }
    }
    if told > 0 {
        bail!("{told} lines or names are not English: see `cargo xtask lint-english`");
    }
    Ok(())
}

fn says(character: char) -> String {
    format!(
        "`{character}` (U+{:04X}) is not English: write it in English, or as an escape where a test needs the character itself",
        u32::from(character)
    )
}

/// The first character of each line of `text` that is not English.
#[must_use]
pub fn check(text: &str) -> Vec<Foreign> {
    let lines = text.lines().enumerate();
    lines
        .filter_map(|(at, line)| {
            let character = line.chars().find(|&character| foreign(character))?;
            Some(Foreign {
                line: at + 1,
                character,
            })
        })
        .collect()
}

/// Whether `character` is a letter of a language other than English, or
/// a mark of East Asian writing. A symbol, as an arrow, a dash or an
/// emoji, is of no language.
fn foreign(character: char) -> bool {
    !character.is_ascii()
        && (character.is_alphabetic()
            || matches!(character, '\u{3000}'..='\u{303f}' | '\u{ff00}'..='\u{ffef}'))
}

#[cfg(test)]
mod tests {
    use super::{Foreign, check};

    fn first(text: &str) -> Vec<(usize, char)> {
        let found = check(text).into_iter();
        found
            .map(|Foreign { line, character }| (line, character))
            .collect()
    }

    #[test]
    fn letters_of_japanese_are_not_english() {
        let text = "let a = 1;\n// \u{3042}\u{30a2}\nlet b = \"\u{6f22}\u{5b57}\";\n";
        assert_eq!(first(text), [(2, '\u{3042}'), (3, '\u{6f22}')]);
    }

    #[test]
    fn marks_of_east_asian_writing_are_not_english() {
        for mark in ['\u{3001}', '\u{3002}', '\u{300c}', '\u{30fc}', '\u{ff01}'] {
            assert_eq!(first(&format!("a{mark}b")), [(1, mark)]);
        }
    }

    #[test]
    fn letters_of_other_languages_are_not_english() {
        for letter in ['\u{e9}', '\u{44f}', '\u{d55c}', '\u{1d45e}'] {
            assert_eq!(first(&format!("a{letter}b")), [(1, letter)]);
        }
    }

    #[test]
    fn symbols_are_of_no_language() {
        let text = "a \u{2192} b \u{2026} \u{2014} \u{b7} \u{2713} \u{1f600} \u{2500}\n";
        assert_eq!(first(text), []);
    }

    #[test]
    fn an_escape_of_a_letter_is_english() {
        assert_eq!(first(r#"let a = "\u{3042}";"#), []);
    }
}
