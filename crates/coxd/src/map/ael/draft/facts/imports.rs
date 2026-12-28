//! What the source files of a repository's packages import, read line
//! by line with no index of the code: the types each file declares,
//! what of the repository's source each imports, and where a driver of
//! a store or a client of a service outside is used. It stands behind
//! [`scan`] alone, so that an index of the code can take its place.

use std::collections::{BTreeMap, BTreeSet};

use super::known::{self, Known};
use super::{
    Ecosystem, Found, OutsideKind, Package, Reference, StoreSource, StoreTrace, Tree, folder, join,
    key_of, within,
};

/// What the imports of a repository's source say.
pub(super) struct Scanned {
    pub stores: Vec<StoreTrace>,
    pub outside: Vec<Found>,
    pub types: BTreeMap<String, usize>,
    pub references: Vec<Reference>,
}

/// How many places a driver of a store is told with.
const PLACES: usize = 5;

/// Where the packages' source is, to tell what an import names from.
struct Places<'p> {
    packages: &'p [Package],
    /// Every folder with a source file under it.
    folders: BTreeSet<String>,
    /// Every source file.
    files: BTreeSet<&'p str>,
}

impl Places<'_> {
    /// The package that holds `path`.
    fn holder(&self, path: &str) -> Option<&Package> {
        let holding = self.packages.iter();
        let holding = holding.filter(|package| within(&package.dir, path));
        holding.max_by_key(|package| package.dir.len())
    }

    /// Where the source of the package in `dir` starts: its `src`, when
    /// it has source there.
    fn root(&self, dir: &str) -> String {
        let src = join(dir, "src");
        if self.folders.contains(&src) {
            src
        } else {
            dir.to_owned()
        }
    }

    /// The source file `path` names, with its extension or without, or
    /// the folder of source it names.
    fn named(&self, path: &str) -> Option<String> {
        if self.files.contains(path) {
            return Some(path.to_owned());
        }
        let stem = format!("{path}.");
        let after = self.files.range(stem.as_str()..).next();
        let file = after.filter(|file| {
            let extension = file.strip_prefix(stem.as_str());
            extension.is_some_and(|extension| !extension.contains('/'))
        });
        let folder = || self.folders.contains(path).then(|| path.to_owned());
        file.map(|file| (*file).to_owned()).or_else(folder)
    }

    /// What stands for `path`, which an import names, among the source:
    /// the file or the folder it names, or else the nearest above it in
    /// its package that is one, or the package.
    fn stands(&self, path: &str) -> Option<String> {
        let package = self.holder(path)?;
        let mut at = path;
        while !at.is_empty() && within(&package.dir, at) {
            if let Some(named) = self.named(at) {
                return Some(named);
            }
            at = folder(at);
        }
        Some(key_of(&package.dir))
    }
}

/// The modules and packages the line `line` of a file in the language
/// of `extension` imports, as it names them.
fn imported(extension: &str, line: &str, listing: &mut bool) -> Vec<String> {
    let said = line.trim();
    let between = |said: &str, open: char| -> Option<String> {
        let rest = said.split_once(open)?.1;
        Some(rest.split_once(open)?.0.to_owned())
    };
    let first = |said: &str| between(said, '"').or_else(|| between(said, '\''));
    match extension {
        "go" => {
            if said.starts_with("import (") {
                *listing = true;
                return Vec::new();
            }
            if *listing && said.starts_with(')') {
                *listing = false;
            }
            let one = said.strip_prefix("import ").filter(|_| !*listing);
            let named = if *listing { Some(said) } else { one };
            named
                .and_then(|said| between(said, '"'))
                .into_iter()
                .collect()
        }
        "rs" => Vec::new(),
        _ => {
            let mut found = Vec::new();
            let leading = said.starts_with("import ") || said.starts_with("export ");
            if let Some((_, after)) = said.rsplit_once(" from ")
                && (leading || said.starts_with('}'))
            {
                found.extend(first(after));
            } else if said.starts_with("import ") {
                found.extend(first(said));
            }
            for call in ["require(", "import("] {
                let calls = said.match_indices(call);
                found.extend(calls.filter_map(|(at, _)| {
                    let after = &said[at + call.len()..];
                    let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                    between(after, quote)
                }));
            }
            found
        }
    }
}

/// What follows each `name::` in the Rust line `line`.
fn after<'l>(line: &'l str, name: &'l str) -> impl Iterator<Item = &'l str> {
    line.match_indices(name).filter_map(move |(at, _)| {
        let before = line[..at].chars().next_back();
        let inside = before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        line[at + name.len()..]
            .strip_prefix("::")
            .filter(|_| !inside)
    })
}

/// Whether `c` is of a Rust name.
fn of_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The words a Rust path of a file's own crate starts with.
const STARTS: [&str; 3] = ["crate::", "super::", "self::"];

/// Where the first path of its own crate starts in the Rust line `said`.
fn starts(said: &str) -> Option<usize> {
    let start = |word: &str| {
        let found = said.match_indices(word).find(|(at, _)| {
            let before = said[..*at].chars().next_back();
            !before.is_some_and(of_name)
        });
        found.map(|(at, _)| at)
    };
    STARTS.iter().filter_map(|word| start(word)).min()
}

/// The paths of its own crate a Rust file names, read line by line: a
/// list in braces goes on over the lines that follow.
#[derive(Default)]
struct Paths {
    /// The path each list in braces that is open follows, the outermost
    /// first.
    open: Vec<Vec<String>>,
}

impl Paths {
    /// The paths the line `line` names, each by its names from `crate`,
    /// `super` or `self` on: the path that follows one of them, and
    /// each a list in braces after it names, as `crate::{one::A,
    /// other}` names two.
    fn read(&mut self, line: &str) -> Vec<Vec<String>> {
        let mut found = Vec::new();
        let mut said = line.split("//").next().unwrap_or_default();
        while !said.is_empty() {
            if self.open.is_empty() {
                let Some(at) = starts(said) else {
                    break;
                };
                said = &said[at..];
            }
            said = self.tree(said, &mut found);
        }
        found
    }

    /// Reads the path `said` starts with, or goes on with, into
    /// `found`, with all a list in braces names, and answers what
    /// follows it on the line.
    fn tree<'l>(&mut self, said: &'l str, found: &mut Vec<Vec<String>>) -> &'l str {
        // The names of the path that is read, after those its list
        // follows, and whether it is one: `self` in a list names the
        // list's own path.
        let mut path: Vec<String> = Vec::new();
        let mut named = false;
        let mut renamed = false;
        let mut before = ' ';
        let mut at = 0;
        let whole = |open: &[Vec<String>], path: &[String]| {
            let around = open.last().map_or(&[][..], Vec::as_slice);
            [around, path].concat()
        };
        while let Some(c) = said[at..].chars().next() {
            let here = at;
            at += c.len_utf8();
            let listed = !self.open.is_empty();
            if of_name(c) {
                let rest = &said[here..];
                let end = rest.find(|c: char| !of_name(c)).unwrap_or(rest.len());
                let name = &rest[..end];
                at = here + end;
                if name == "as" && named {
                    renamed = true;
                } else if !std::mem::take(&mut renamed) {
                    if !(listed && name == "self") {
                        path.push(name.to_owned());
                    }
                    named = true;
                }
            } else if c == '{' && before == ':' {
                self.open.push(whole(&self.open, &path));
                path.clear();
                named = false;
            } else if c != ':' && (listed || !c.is_whitespace() || named) {
                let ends = !listed || matches!(c, ',' | '}');
                if ends && std::mem::take(&mut named) {
                    found.push(whole(&self.open, &path));
                    path.clear();
                }
                if listed && c == '}' {
                    self.open.pop();
                }
                if !listed || self.open.is_empty() {
                    return &said[at..];
                }
            }
            before = c;
        }
        if named {
            found.push(whole(&self.open, &path));
        }
        ""
    }
}

/// The folder the modules of the Rust file `file` are in: its own,
/// where it is what a folder or a crate is entered by.
fn modules_of(file: &str) -> &str {
    let stem = file.strip_suffix(".rs").unwrap_or(file);
    let name = stem.rsplit('/').next().unwrap_or(stem);
    if matches!(name, "mod" | "lib" | "main") {
        folder(file)
    } else {
        stem
    }
}

/// The engine the Prisma schemas of the package in `dir` of `tree` name
/// as their data source's provider, or else those of the repository,
/// when they all name one.
fn provider(tree: &Tree<'_>, dir: &str) -> Option<&'static str> {
    let schemas = |dir: &str| -> Vec<&str> {
        let under = tree.under(dir);
        under.filter(|file| super::ends(file, "prisma")).collect()
    };
    let own = schemas(dir);
    let schemas = if own.is_empty() { schemas("") } else { own };
    let mut engines = schemas.iter().filter_map(|schema| {
        let text = tree.text(schema)?;
        let mut source = false;
        text.lines().map(str::trim).find_map(|line| {
            source = (source || line.starts_with("datasource ")) && !line.starts_with('}');
            let said = line.strip_prefix("provider").filter(|_| source)?;
            let said = said.trim_start().strip_prefix('=')?;
            known::provider(said.trim().trim_matches('"'))
        })
    });
    let first = engines.next()?;
    engines.all(|engine| engine == first).then_some(first)
}

/// Whether the line `line` is a comment alone.
fn comment(line: &str) -> bool {
    let said = line.trim_start();
    ["//", "#", "*", "/*"]
        .iter()
        .any(|mark| said.starts_with(mark))
}

/// The hosts of the URLs in `line`, but those that tell nothing.
pub(crate) fn hosts(line: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for scheme in ["https://", "http://"] {
        for (at, _) in line.match_indices(scheme) {
            let after = &line[at + scheme.len()..];
            let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'));
            let (host, rest) = after.split_at(end.unwrap_or(after.len()));
            let host = host.trim_matches('.').to_ascii_lowercase();
            let worked_out = rest.starts_with(['$', '{', '%']);
            let named = host.contains('.') && host.chars().any(|c| c.is_ascii_alphabetic());
            if named && !worked_out && !known::noise(&host) {
                hosts.push(host);
            }
        }
    }
    hosts
}

/// What a line names to start as a process of its own.
#[derive(Debug, PartialEq, Eq)]
enum Start {
    /// A program, by the name the code says in a string.
    Named(String),
    /// What the code works out as it runs: a variable, a setting.
    Worked,
}

/// The calls that start a process in a file of the language of
/// `extension`: each as it is written up to the bracket its arguments
/// follow, with how many arguments come before the program, and
/// whether it is one only when it stands alone, as `exec`, which other
/// things have as a method too.
fn starters(extension: &str) -> &'static [(&'static str, usize, bool)] {
    match extension {
        "rs" => &[("Command::new(", 0, false)],
        "go" => &[
            ("exec.Command(", 0, false),
            ("exec.CommandContext(", 1, false),
        ],
        "py" => &[
            ("subprocess.run(", 0, false),
            ("subprocess.Popen(", 0, false),
            ("subprocess.call(", 0, false),
            ("subprocess.check_call(", 0, false),
            ("subprocess.check_output(", 0, false),
        ],
        "c" | "h" => &[],
        _ => &[
            ("spawn(", 0, false),
            ("spawnSync(", 0, false),
            ("execFile(", 0, false),
            ("execFileSync(", 0, false),
            ("exec(", 0, true),
            ("execSync(", 0, true),
        ],
    }
}

/// What the line `line` of a file in the language of `extension` starts
/// as processes: of each call that starts one, the first word of the
/// string it names the program with, or that it names it otherwise.
fn started(extension: &str, line: &str) -> Vec<Start> {
    let mut found = Vec::new();
    for (call, before, alone) in starters(extension) {
        for (at, _) in line.match_indices(call) {
            let last = line[..at].chars().next_back();
            let method = last == Some('.') && !line[..at].ends_with("child_process.");
            if last.is_some_and(of_name) || (*alone && method) {
                continue;
            }
            let mut said = line[at + call.len()..].trim_start();
            for _ in 0..*before {
                said = said
                    .split_once(',')
                    .map_or("", |(_, rest)| rest.trim_start());
            }
            let said = said.strip_prefix('[').map_or(said, str::trim_start);
            let Some(quote) = said.chars().next() else {
                continue;
            };
            if !matches!(quote, '"' | '\'' | '`') {
                found.push(Start::Worked);
                continue;
            }
            let Some((literal, _)) = said[1..].split_once(quote) else {
                continue;
            };
            let word = literal.split_whitespace().next().unwrap_or_default();
            found.push(known::program(word).map_or(Start::Worked, Start::Named));
        }
    }
    found
}

/// The programs the line `line` names in a string of its own, of those
/// whose name alone tells of them (see [`known::Started::Named`]). A
/// string a `:` follows is a key of what is written there, and names
/// none.
fn named(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    for quote in ['"', '\'', '`'] {
        let mut pieces = line.split(quote);
        pieces.next();
        while let (Some(literal), Some(after)) = (pieces.next(), pieces.next()) {
            let known = known::tool(literal);
            let named = known.is_some_and(|tool| tool.started == known::Started::Named);
            if named && !after.trim_start().starts_with(':') {
                found.push(literal.to_owned());
            }
        }
    }
    found
}

/// Whether the file `path` is one of settings, which code reads names
/// from as it runs.
fn settings(path: &str) -> bool {
    ["json", "toml", "yaml", "yml"]
        .iter()
        .any(|extension| super::ends(path, extension))
}

/// Whether a program named in the file `named` is started by the code
/// of the file `starting`, which starts a process by a name it works
/// out: the same file, one beside it in its folder, one under the
/// folder named as it is, where its modules are, or the one its own
/// folder is named as.
fn beside(starting: &str, named: &str) -> bool {
    let stem = |path: &'_ str| {
        path.rsplit_once('.')
            .map_or(path, |(stem, _)| stem)
            .to_owned()
    };
    folder(starting) == folder(named)
        || within(&stem(starting), named)
        || folder(starting) == stem(named)
}

/// Whether the line `line` declares a type.
fn declares(line: &str) -> bool {
    let mut said = line.trim_start();
    for before in [
        "export ",
        "default ",
        "declare ",
        "abstract ",
        "pub(crate) ",
        "pub ",
    ] {
        said = said.strip_prefix(before).unwrap_or(said);
    }
    let kinds = [
        "struct ",
        "enum ",
        "trait ",
        "class ",
        "interface ",
        "type ",
    ];
    kinds.iter().any(|kind| said.starts_with(kind))
}

/// What a file's imports are told into as they are read.
#[derive(Default)]
struct Told {
    /// How many types each file declares.
    types: BTreeMap<String, usize>,
    references: BTreeMap<(String, String), usize>,
    /// The files that use each known dependency of each package, by the
    /// package's folder and the name the dependency is known by.
    used: BTreeMap<(String, &'static str), Vec<String>>,
    outside: Vec<Found>,
    /// The files whose code starts a process by a name it works out.
    worked: BTreeSet<String>,
    /// The programs a string of the code names, where no call starts
    /// them by it: each with the folder of its package and its place.
    named: Vec<(String, String, String)>,
}

/// The trace that the code of the package in `dir` starts the program
/// `name` at `at`.
fn program(dir: &str, name: String, at: String) -> Found {
    Found {
        kind: OutsideKind::Program,
        value: name,
        package: Some(dir.to_owned()),
        at,
        label: None,
        code: true,
    }
}

/// Adds to `told` the programs named where code starts a process by a
/// name it works out: one the code beside it names in a string, and one
/// a file of settings beside it names, which the code reads the name
/// from.
fn name_programs(tree: &Tree<'_>, places: &Places<'_>, told: &mut Told) {
    for file in tree.files.iter().filter(|file| settings(file)) {
        let starts = told.worked.iter().any(|starting| beside(starting, file));
        let package = places.holder(file).filter(|_| starts);
        let Some(package) = package.filter(|of| !known::development(&file[of.dir.len()..])) else {
            continue;
        };
        let text = tree.text(file).unwrap_or_default();
        for (at, line) in text.lines().enumerate() {
            let here = format!("{file}:{}", at + 1);
            let named = named(line).into_iter();
            (told.named).extend(named.map(|name| (package.dir.clone(), name, here.clone())));
        }
    }
    let named = std::mem::take(&mut told.named).into_iter();
    let named = named.filter(|(_, _, at)| {
        let file = at.rsplit_once(':').map_or(at.as_str(), |(file, _)| file);
        told.worked.iter().any(|starting| beside(starting, file))
    });
    (told.outside).extend(named.map(|(dir, name, at)| program(&dir, name, at)));
}

/// What the files `sources` of `tree`, the source of `packages`, say by
/// their imports and their URLs.
pub(super) fn scan(tree: &Tree<'_>, packages: &[Package], sources: &[String]) -> Scanned {
    let mut folders = BTreeSet::new();
    for file in sources {
        let mut at = folder(file);
        while !at.is_empty() && folders.insert(at.to_owned()) {
            at = folder(at);
        }
    }
    let places = Places {
        packages,
        folders,
        files: sources.iter().map(String::as_str).collect(),
    };
    let mut told = Told::default();
    for file in sources {
        let Some(package) = places.holder(file) else {
            continue;
        };
        let Some(text) = tree.text(file) else {
            continue;
        };
        read(&places, package, file, &text, &mut told);
    }
    // A dependency a manifest names is a trace though no file is seen
    // to import it.
    for package in packages {
        for need in &package.needs {
            if let Some((name, _)) = known::dependency(need) {
                told.used.entry((package.dir.clone(), name)).or_default();
            }
        }
    }
    let mut stores: BTreeMap<String, StoreTrace> = BTreeMap::new();
    for ((dir, name), files) in &told.used {
        match known::dependency(name) {
            Some((_, Known::Store(kind, engine))) => {
                // Prisma reaches whichever database its schema names.
                let said = (*name == known::PRISMA).then(|| provider(tree, dir));
                let engine = said.flatten().unwrap_or(engine);
                let key = format!("{}#{engine}", key_of(dir));
                let store = stores.entry(key.clone()).or_insert_with(|| StoreTrace {
                    key,
                    kind,
                    engine: engine.to_owned(),
                    source: StoreSource::Driver {
                        dependency: (*name).to_owned(),
                        package: dir.clone(),
                        files: Vec::new(),
                        places: Vec::new(),
                    },
                });
                if let StoreSource::Driver {
                    files: seen,
                    places,
                    ..
                } = &mut store.source
                {
                    places.extend(files.iter().cloned());
                    places.sort();
                    *seen = places.iter().take(PLACES).cloned().collect();
                }
            }
            Some((_, Known::Outside(label))) => {
                let found = |at: String| Found {
                    kind: OutsideKind::Sdk,
                    value: (*name).to_owned(),
                    package: Some(dir.clone()),
                    at,
                    label: Some(label),
                    code: true,
                };
                if files.is_empty() {
                    let manifest = match places.holder(&join(dir, "x")).map(|of| of.ecosystem) {
                        Some(Ecosystem::Cargo) => "Cargo.toml",
                        Some(Ecosystem::Go) => "go.mod",
                        _ => "package.json",
                    };
                    told.outside.push(found(join(dir, manifest)));
                }
                told.outside.extend(files.iter().cloned().map(found));
            }
            _ => {}
        }
    }
    name_programs(tree, &places, &mut told);
    let references = told.references.into_iter();
    Scanned {
        stores: stores.into_values().collect(),
        outside: told.outside,
        types: told.types,
        references: references
            .map(|((from, to), count)| Reference { from, to, count })
            .collect(),
    }
}

/// Reads the file `file` of `package`, whose text is `text`, into
/// `told`.
#[expect(
    clippy::too_many_lines,
    reason = "one pass over a file's lines, a rule after another"
)]
fn read(places: &Places<'_>, package: &Package, file: &str, text: &str, told: &mut Told) {
    let extension = file.rsplit('.').next().unwrap_or_default();
    let root = places.root(&package.dir);
    // A folder of the package's own source is the product's whatever
    // it is called, as its `tools`, unless it is of the tests; beside
    // the source, such a name says a developer's tool.
    let traced = if root != package.dir && within(&root, file) {
        !known::tested(&file[root.len()..])
    } else {
        !known::development(&file[package.dir.len()..])
    };
    // The crates and the known dependencies a Rust file may name.
    let crates: Vec<(String, &Package)> = (places.packages.iter())
        .filter(|other| other.ecosystem == Ecosystem::Cargo && other.dir != package.dir)
        .map(|other| (other.name.replace('-', "_"), other))
        .collect();
    let drivers: Vec<(String, &'static str)> = (package.needs.iter())
        .filter_map(|need| Some((need.replace('-', "_"), known::dependency(need)?.0)))
        .collect();
    let mut types = 0;
    let mut listing = false;
    // What a Rust file marks as its tests: the item after the mark,
    // and all that follows once that is a module written out there.
    let mut marked = false;
    let mut tested = false;
    let mut paths = Paths::default();
    let refer = |to: Option<String>, told: &mut Told| {
        if let Some(to) = to.filter(|to| to != file) {
            *told.references.entry((file.to_owned(), to)).or_default() += 1;
        }
    };
    for (at, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        types += usize::from(declares(line));
        let here = format!("{file}:{}", at + 1);
        let said = line.trim();
        let mut skipped = tested;
        if extension == "rs" && said == "#[cfg(test)]" {
            marked = true;
            skipped = true;
        } else if marked {
            skipped = true;
            marked = said.starts_with("#[");
            tested |= !marked && said.ends_with('{') && said.split(' ').any(|word| word == "mod");
        }
        let quoted = line.contains(['"', '\'', '`']);
        let code = traced && !skipped && !comment(line) && quoted;
        told.outside
            .extend(hosts(line).into_iter().map(|host| Found {
                kind: OutsideKind::Host,
                value: host,
                package: Some(package.dir.clone()),
                at: here.clone(),
                label: None,
                code,
            }));
        if comment(line) {
            continue;
        }
        if traced && !skipped {
            let mut direct: Vec<String> = Vec::new();
            for start in started(extension, line) {
                match start {
                    Start::Named(name) => direct.push(name),
                    Start::Worked => {
                        told.worked.insert(file.to_owned());
                    }
                }
            }
            let indirect = named(line).into_iter();
            let indirect = indirect.filter(|name| !direct.contains(name));
            (told.named).extend(indirect.map(|name| (package.dir.clone(), name, here.clone())));
            let direct = direct.into_iter();
            (told.outside).extend(direct.map(|name| program(&package.dir, name, here.clone())));
        }
        if extension == "rs" {
            for path in paths.read(line) {
                let mut names = path.iter().map(String::as_str).peekable();
                let own = modules_of(file);
                let mut at = match names.next() {
                    Some("crate") => root.as_str(),
                    Some("self") => own,
                    Some("super") => folder(own),
                    _ => continue,
                };
                while names.next_if_eq(&"super").is_some() {
                    at = folder(at);
                }
                let to = names.fold(at.to_owned(), |at, name| join(&at, name));
                refer(places.stands(&to), told);
            }
            for (name, other) in &crates {
                if after(line, name).next().is_some() {
                    refer(Some(key_of(&other.dir)), told);
                }
            }
            for (name, known) in &drivers {
                if traced && after(line, name).next().is_some() {
                    let used = told.used.entry((package.dir.clone(), known)).or_default();
                    used.push(here.clone());
                }
            }
            continue;
        }
        for named in imported(extension, line, &mut listing) {
            if let Some((known, _)) = known::dependency(&named) {
                if traced {
                    let used = told.used.entry((package.dir.clone(), known)).or_default();
                    used.push(here.clone());
                }
                continue;
            }
            let to = if named.starts_with('.') {
                places.stands(&join(folder(file), &named))
            } else if let Some(below) = named.strip_prefix("@/").or(named.strip_prefix("~/")) {
                places.stands(&join(&root, below))
            } else {
                let other = places.packages.iter().filter(|other| {
                    other.called.iter().any(|called| {
                        let below = named.strip_prefix(called.as_str());
                        !called.is_empty()
                            && below.is_some_and(|below| below.is_empty() || below.starts_with('/'))
                    })
                });
                let other = other.max_by_key(|other| other.called.iter().map(String::len).max());
                other.and_then(|other| {
                    if other.dir != package.dir {
                        return Some(key_of(&other.dir));
                    }
                    // A Go file names a folder of its own module by the
                    // module's path.
                    let called = other
                        .called
                        .iter()
                        .find(|called| named.starts_with(*called))?;
                    places.stands(&join(&other.dir, &named[called.len()..]))
                })
            };
            refer(to, told);
        }
    }
    told.types.insert(file.to_owned(), types);
}
