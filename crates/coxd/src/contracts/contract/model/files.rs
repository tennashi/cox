//! The files of a contract's own specification: the one the contract
//! names, and every file that one of them takes a module from, as
//! `import retry.* from "../shared/retry"`.
//!
//! Quint reads `<path>.qnt` from the folder of the file that imports it,
//! and so is each found here. A file is read only when it is in the
//! project's folder, whatever links lead to it, and files that import
//! each other in a circle are refused, as Quint refuses them.

use std::io;
use std::path::{Path, PathBuf};

use super::super::grounds;
use super::quint;
use crate::contracts::japanese::Phrase;

/// How many files a specification may be of.
const MOST: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Files {
    /// Each by its path from the contract's folder, as `orders.qnt` and
    /// `../shared/retry.qnt`, with its text: the one the contract names,
    /// then the others, each where it is first imported.
    pub all: Vec<(String, String)>,
    /// The folders from the highest one that a file is in down to the
    /// contract's own, which a copy keeps, so that each import of it
    /// leads to its file.
    under: PathBuf,
}

/// A file by its path from the contract's folder: how many folders up,
/// then the names down.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Name {
    up: usize,
    down: Vec<String>,
}

impl Name {
    fn of(name: &str) -> Self {
        Self {
            up: 0,
            down: vec![name.to_owned()],
        }
    }

    fn written(&self) -> String {
        let up = std::iter::repeat_n("..", self.up);
        let all: Vec<&str> = up.chain(self.down.iter().map(String::as_str)).collect();
        all.join("/")
    }

    /// The file that this one imports as `path`. `below` are the folders
    /// from the project's down to the contract's.
    fn imports(&self, path: &str, below: &[String]) -> Result<Self, grounds::Unread> {
        if path.starts_with('/') || path.contains('\\') {
            return Err(grounds::Unread::Outside);
        }
        let Self { mut up, mut down } = self.clone();
        down.pop();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => up += usize::from(down.pop().is_none()),
                part => down.push(part.to_owned()),
            }
        }
        if up > below.len() {
            return Err(grounds::Unread::Outside);
        }
        *down.last_mut().ok_or(grounds::Unread::NoFile)? += ".qnt";
        // `../orders/types.qnt` of the folder `orders` is its `types.qnt`.
        while up > 0 && down.len() > 1 && down[0] == below[below.len() - up] {
            down.remove(0);
            up -= 1;
        }
        Ok(Self { up, down })
    }
}

struct Walk<'w> {
    home: &'w Path,
    root: &'w Path,
    below: Vec<String>,
    read: Vec<(Name, String)>,
    /// The files from the contract's to the one that is read now, each
    /// imported by the one before it.
    open: Vec<Name>,
}

impl Walk<'_> {
    /// Reads `name`, which `by` imports, and all it imports.
    fn take(&mut self, name: Name, by: Option<&str>) -> Result<(), Phrase> {
        if let Some(from) = self.open.iter().position(|one| *one == name) {
            let circle = self.open[from..].iter().chain([&name]);
            let circle: Vec<String> = circle.map(Name::written).collect();
            let circle = circle.join(" → ");
            return Err(Phrase::new(
                format!("the files of the model import each other in a circle: {circle}"),
                format!("モデルのファイルの `import` が循環している: {circle}"),
            ));
        }
        if self.read.iter().any(|(one, _)| *one == name) {
            return Ok(());
        }
        let written = name.written();
        if self.read.len() == MOST {
            return Err(Phrase::new(
                format!("the model is of more than {MOST} files: {written} is not read"),
                format!("モデルのファイルが {MOST} を超える: {written} は読み込まない"),
            ));
        }
        let text = grounds::text(&self.home.join(&written), self.root);
        let (_, text) = text.map_err(|why| imported(why.says(&written), by))?;
        let imports = quint::File::read(&written, &text).imports;
        self.read.push((name.clone(), text));
        self.open.push(name);
        for path in imports {
            let name = &self.open[self.open.len() - 1];
            let next = name.imports(&path, &self.below);
            let next =
                next.map_err(|why| imported(why.says(&format!("\"{path}\"")), Some(&written)))?;
            self.take(next, Some(&written))?;
        }
        self.open.pop();
        Ok(())
    }
}

/// `why` a file is not read, with the file that imports it.
fn imported(why: Phrase, by: Option<&str>) -> Phrase {
    match by {
        Some(by) => Phrase::new(
            format!("{} ({by} imports it)", why.en),
            format!("{}（{by} が `import` している）", why.ja),
        ),
        None => why,
    }
}

impl Files {
    /// The specification `file` of the contract's folder `home`, with all
    /// it imports, of the project in `root`.
    ///
    /// # Errors
    ///
    /// Why one of them is not read.
    pub fn read(home: &Path, root: &Path, file: &str) -> Result<Self, Phrase> {
        // As they are written, or else as they are once links are
        // followed, as the system's temporary files are named both ways.
        let below = home.strip_prefix(root).map(Path::to_owned).ok();
        let below = below.or_else(|| {
            let (home, root) = (home.canonicalize().ok()?, root.canonicalize().ok()?);
            Some(home.strip_prefix(root).ok()?.to_owned())
        });
        let below = below.iter().flat_map(|below| below.components());
        let mut walk = Walk {
            home,
            root,
            below: below
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect(),
            read: Vec::new(),
            open: Vec::new(),
        };
        walk.take(Name::of(file), None)?;
        let up = walk.read.iter().map(|(name, _)| name.up).max().unwrap_or(0);
        Ok(Self {
            under: walk.below[walk.below.len() - up..].iter().collect(),
            all: (walk.read.into_iter())
                .map(|(name, text)| (name.written(), text))
                .collect(),
        })
    }

    /// Writes the files into the folder `into`, each where the others
    /// import it from, and answers the folder of the one the contract
    /// names.
    ///
    /// # Errors
    ///
    /// When the disk refuses, with the file it refuses.
    pub fn copied(&self, into: &Path) -> io::Result<PathBuf> {
        let within = into.join(&self.under);
        for (name, text) in &self.all {
            let mut file = within.clone();
            for part in name.split('/') {
                if part == ".." {
                    file.pop();
                } else {
                    file.push(part);
                }
            }
            let told = |error: io::Error| io::Error::new(error.kind(), format!("{name}: {error}"));
            if !file.starts_with(into) {
                return Err(told(io::Error::other("it leads out of the copy")));
            }
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder).map_err(told)?;
            }
            std::fs::write(file, text).map_err(told)?;
        }
        Ok(within)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn below() -> Vec<String> {
        ["contracts", "orders"].map(str::to_owned).into()
    }

    fn imports(by: &str, path: &str) -> Option<String> {
        let mut by: Vec<&str> = by.split('/').collect();
        let up = by.iter().take_while(|part| **part == "..").count();
        let down = by.split_off(up);
        let by = Name {
            up,
            down: down.into_iter().map(str::to_owned).collect(),
        };
        let found = by.imports(path, &below());
        found.ok().map(|name| name.written())
    }

    #[test]
    fn an_import_is_found_from_the_folder_of_the_file_that_has_it() {
        for (by, path, found) in [
            ("orders.qnt", "./lib/types", Some("lib/types.qnt")),
            ("orders.qnt", "lib/types", Some("lib/types.qnt")),
            ("lib/types.qnt", "../orders", Some("orders.qnt")),
            ("lib/types.qnt", "./more", Some("lib/more.qnt")),
            ("orders.qnt", "../shared/retry", Some("../shared/retry.qnt")),
            (
                "../shared/retry.qnt",
                "./spells",
                Some("../shared/spells.qnt"),
            ),
            (
                "../shared/retry.qnt",
                "../orders/lib/types",
                Some("lib/types.qnt"),
            ),
            (
                "orders.qnt",
                "../../contracts/orders/orders",
                Some("orders.qnt"),
            ),
            (
                "orders.qnt",
                "../../specs/retry",
                Some("../../specs/retry.qnt"),
            ),
            ("orders.qnt", "../../../etc/passwd", None),
            ("../../specs/retry.qnt", "../../elsewhere", None),
            ("orders.qnt", "/etc/passwd", None),
            ("orders.qnt", "", None),
            ("orders.qnt", "lib/..", None),
        ] {
            assert_eq!(imports(by, path).as_deref(), found, "{by} imports {path}");
        }
    }

    #[test]
    fn a_copy_has_each_file_where_the_others_import_it_from() {
        let into = crate::testing::TempDir::new();
        let file = |name: &str| (name.to_owned(), format!("// {name}\n"));
        let all = [
            ("orders.qnt", "contracts/orders/orders.qnt"),
            ("lib/types.qnt", "contracts/orders/lib/types.qnt"),
            ("../shared/retry.qnt", "contracts/shared/retry.qnt"),
            ("../../specs/all.qnt", "specs/all.qnt"),
        ];
        let files = Files {
            all: all.iter().map(|(name, _)| file(name)).collect(),
            under: PathBuf::from("contracts/orders"),
        };
        let within = files.copied(&into).unwrap();
        assert_eq!(within, into.join("contracts/orders"));
        for (name, at) in all {
            let text = std::fs::read_to_string(into.join(at)).unwrap();
            assert_eq!(text, format!("// {name}\n"));
            assert_eq!(std::fs::read_to_string(within.join(name)).unwrap(), text);
        }

        let leaves = Files {
            all: vec![file("../../../out.qnt")],
            under: PathBuf::from("contracts/orders"),
        };
        let refused = leaves.copied(&into.join("copy")).unwrap_err();
        let refused = refused.to_string();
        assert!(refused.starts_with("../../../out.qnt: "), "{refused}");
        assert!(!into.join("out.qnt").exists());
    }
}
