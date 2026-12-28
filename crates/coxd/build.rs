//! Tells coxd what a build of it is, as `wire::VERSION` reads it (see
//! `src/daemon/wire.rs`): what its window and it say to each other, as a
//! hash of the types that go between them, so that a window of another
//! build that says it the same way joins the coxd there; and what coxd
//! does, as a hash of the code of coxd and of the crates it runs, so that
//! the window tells the human when coxd runs code other than its own.
//! Neither comments nor how the code is laid out count, as they change
//! nothing built.
//!
//! `protocol.txt` in the build's `OUT_DIR` lists the types the first hash
//! is of, to tell what changed it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens as _;
use syn::{Attribute, Item, UseTree};

/// The crates that define what a window and coxd say, each by the name
/// its paths start with and the folder of its sources: coxd, and the
/// crates of Cox's own whose types it carries.
const PROTOCOL: &[(&str, &str)] = &[
    ("coxd", "src"),
    ("cox_core", "../cox-core/src"),
    ("cox_acp", "../cox-acp/src"),
];

/// The module of [`PROTOCOL`] that defines what [`SAID`] names.
const WIRE: &[&str] = &["coxd", "daemon", "wire"];

/// What a window and coxd say to each other, from which the types they
/// carry are found, and the `REVISION` that changes what they say when
/// no type does.
const SAID: &[&str] = &["Hello", "ToDaemon", "FromDaemon", "REVISION"];

/// The sources of what two coxds say to each other, which is versioned
/// by hand (`cox_core::peer::SPEAKS`) and no part of what a window and
/// coxd say: were a type a window is told of a type defined there, a
/// change between coxds would turn away the windows of other builds.
const APART: &[&str] = &["../cox-core/src/peer.rs"];

/// The sources of what coxd does: its code and what it serves, the crates
/// of Cox's own it runs, the files of others that any of them builds in,
/// and the versions of all the others.
const DAEMON: &[&str] = &[
    "src",
    "assets",
    "Cargo.toml",
    "../cox-core/src",
    "../cox-core/Cargo.toml",
    "../cox-acp/src",
    "../cox-acp/Cargo.toml",
    "../cox-editor/src",
    "../cox-editor/Cargo.toml",
    "../cox-git/src",
    "../cox-git/Cargo.toml",
    "../cox-mac/src",
    "../cox-mac/Cargo.toml",
    "../cox-map/src",
    "../cox-map/Cargo.toml",
    "../cox-phone-page/src",
    "../cox-phone-page/page",
    "../cox-phone-page/Cargo.toml",
    "../cox/plugins/map",
    "../../Cargo.lock",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-env=COX_PROTOCOL={:016x}", protocol().0);
    println!("cargo::rustc-env=COX_DAEMON={:016x}", daemon().0);
}

/// The hash of the types that go between a window and coxd: those
/// [`SAID`] names, and each type their fields are of, in turn. None of
/// them may be of [`APART`].
fn protocol() -> Hash {
    let mut sources = Sources::default();
    for &(name, folder) in PROTOCOL {
        for file in files(&[folder]) {
            if file.extension().is_some_and(|extension| extension == "rs") {
                let text = fs::read_to_string(&file).expect("a source of coxd is readable");
                let within = file.strip_prefix(folder).expect("a file is in its folder");
                sources.read(&module(name, within), &file, &text);
            }
        }
    }
    let said = sources.said().unwrap_or_else(|unclear| panic!("{unclear}"));
    apart(&said, APART).unwrap_or_else(|shared| panic!("{shared}"));
    let mut hash = Hash::new();
    let mut listed = String::new();
    for (name, definition) in said {
        hash.feed(definition.said.as_bytes());
        writeln!(listed, "{name} {}", definition.file.display()).expect("a string takes it");
    }
    let out = std::env::var_os("OUT_DIR").expect("Cargo names where a build script writes");
    fs::write(Path::new(&out).join("protocol.txt"), listed).expect("`OUT_DIR` is writable");
    hash
}

/// Refuses what `said` has from the `files` of what is kept apart from
/// it. It goes by where a type is defined and not by its name, as a
/// type there may share a name with one that is said.
fn apart(said: &[(String, &Definition)], files: &[&str]) -> Result<(), String> {
    let shared: Vec<&str> = said
        .iter()
        .filter(|(_, definition)| files.iter().any(|file| definition.file == Path::new(file)))
        .map(|(name, _)| name.as_str())
        .collect();
    if shared.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{files:?} define {shared:?}, which a window and coxd say: a change between \
         coxds would change `COX_PROTOCOL`, so say a type of the wire's own instead"
    ))
}

/// The module the file at `within` a crate's sources is, by its path from
/// the crate's `name`.
fn module(name: &str, within: &Path) -> Vec<String> {
    let mut module = vec![name.to_owned()];
    for part in within.with_extension("").components() {
        let part = part.as_os_str().to_string_lossy();
        if !matches!(&*part, "lib" | "main" | "mod") {
            module.push(part.into_owned());
        }
    }
    module
}

/// A type or constant of the sources: the module that defines it, by its
/// path from its crate's name, and what it is called there.
type Key = (Vec<String>, String);

/// The modules of the crates of [`PROTOCOL`], each by its path from its
/// crate's name.
#[derive(Default)]
struct Sources {
    modules: BTreeMap<Vec<String>, Module>,
}

/// What a module's paths can start with, beside its parents and the
/// modules under it.
#[derive(Default)]
struct Module {
    /// Its types and constants, by name. `cfg` can give a name several.
    defined: BTreeMap<String, Vec<Definition>>,
    /// The paths its `use`s give a name to.
    used: BTreeMap<String, Vec<Vec<String>>>,
    /// The paths its `use`s take all of, as `use super::*`.
    globs: Vec<Vec<String>>,
}

/// What a type or constant is: its tokens without doc comments, and the
/// paths that name what goes as it, as its fields' types do.
struct Definition {
    file: PathBuf,
    said: String,
    names: Vec<Vec<String>>,
}

impl Sources {
    /// Takes in the file of `module`, whose `text` is Rust.
    fn read(&mut self, module: &[String], file: &Path, text: &str) {
        let parsed = syn::parse_file(text).expect("a source of coxd parses");
        for above in 1..module.len() {
            self.modules.entry(module[..above].to_vec()).or_default();
        }
        self.items(&parsed.items, module, file);
    }

    /// Adds what `items` define and use to `module`, and to the modules
    /// among them, but for what only tests build.
    fn items(&mut self, items: &[Item], module: &[String], file: &Path) {
        self.modules.entry(module.to_vec()).or_default();
        for item in items {
            if tested(item) {
                continue;
            }
            let fields = |fields: &syn::Fields| -> Vec<syn::Type> {
                fields.iter().map(|field| field.ty.clone()).collect()
            };
            let (name, attributes, generics, of) = match item {
                Item::Mod(inner) => {
                    if let Some((_, items)) = &inner.content {
                        let mut module = module.to_vec();
                        module.push(inner.ident.to_string());
                        self.items(items, &module, file);
                    }
                    continue;
                }
                Item::Use(item) => {
                    let module = self.modules.entry(module.to_vec()).or_default();
                    used(&item.tree, &mut Vec::new(), module);
                    continue;
                }
                Item::Struct(item) => (
                    &item.ident,
                    &item.attrs,
                    Some(&item.generics),
                    fields(&item.fields),
                ),
                Item::Enum(item) => (
                    &item.ident,
                    &item.attrs,
                    Some(&item.generics),
                    item.variants
                        .iter()
                        .flat_map(|variant| fields(&variant.fields))
                        .collect(),
                ),
                Item::Union(item) => (
                    &item.ident,
                    &item.attrs,
                    Some(&item.generics),
                    fields(&syn::Fields::Named(item.fields.clone())),
                ),
                Item::Type(item) => (
                    &item.ident,
                    &item.attrs,
                    Some(&item.generics),
                    vec![(*item.ty).clone()],
                ),
                Item::Const(item) => (&item.ident, &item.attrs, None, vec![(*item.ty).clone()]),
                _ => continue,
            };
            let mut said = String::new();
            undocumented(item.to_token_stream(), &mut said);
            let mut names = Vec::new();
            for ty in of {
                paths(ty.to_token_stream(), &mut names);
            }
            stand_ins(attributes, &mut names);
            // A parameter of the type is whatever its user says, which
            // that user's own fields name.
            let parameters: Vec<String> = generics
                .into_iter()
                .flat_map(syn::Generics::type_params)
                .map(|parameter| parameter.ident.to_string())
                .collect();
            names.retain(|path| !(path.len() == 1 && parameters.contains(&path[0])));
            self.modules
                .entry(module.to_vec())
                .or_default()
                .defined
                .entry(name.to_string())
                .or_default()
                .push(Definition {
                    file: file.to_owned(),
                    said,
                    names,
                });
        }
    }

    /// The types and constants a window and coxd say, each with its path,
    /// in the order of their paths: those [`SAID`] names in [`WIRE`], and
    /// each one their definitions name, in turn, as Rust reads the name
    /// where it is written. Or, when a name is in no scope this can
    /// follow while a type of the sources goes by it, what is unclear:
    /// taking every type of that name would make a change to one that is
    /// never said a change to what is said.
    fn said(&self) -> Result<Vec<(String, &Definition)>, String> {
        let wire: Vec<String> = WIRE.iter().map(|&part| part.to_owned()).collect();
        let mut taken: BTreeSet<Key> = BTreeSet::new();
        let mut named: Vec<Key> = SAID
            .iter()
            .map(|&name| (wire.clone(), name.to_owned()))
            .collect();
        while let Some((module, name)) = named.pop() {
            if taken.contains(&(module.clone(), name.clone())) {
                continue;
            }
            let definitions = self
                .modules
                .get(&module)
                .and_then(|module| module.defined.get(&name))
                .ok_or_else(|| format!("`{}` defines no `{name}`", module.join("::")))?;
            for definition in definitions {
                for path in &definition.names {
                    match self.follow(&module, path, 32) {
                        Some(found) => named.extend(found),
                        None => self.unclear(path, &name, definition)?,
                    }
                }
            }
            taken.insert((module, name));
        }
        Ok(taken
            .iter()
            .flat_map(|(module, name)| {
                let path = format!("{}::{name}", module.join("::"));
                self.modules[module].defined[name]
                    .iter()
                    .map(move |definition| (path.clone(), definition))
            })
            .collect())
    }

    /// What `path` names, written in `module`: the types and constants of
    /// the sources, none when it leads out of them, as into `std`, or
    /// `None` when it is in no scope this can follow within `steps`, as a
    /// name of the prelude is, or a trait.
    fn follow(&self, module: &[String], path: &[String], steps: u8) -> Option<Vec<Key>> {
        let steps = steps.checked_sub(1)?;
        let (first, rest) = path.split_first()?;
        let here = self.modules.get(module)?;
        match first.as_str() {
            "crate" => return self.follow(&module[..1], rest, steps),
            "self" => return self.follow(module, rest, steps),
            "super" => return self.follow(module.split_last()?.1, rest, steps),
            _ => {}
        }
        if here.defined.contains_key(first) {
            return Some(vec![(module.to_vec(), first.clone())]);
        }
        if let Some(ways) = here.used.get(first) {
            let mut found = Vec::new();
            for way in ways {
                found.extend(self.follow(module, &[way, rest].concat(), steps)?);
            }
            return Some(found);
        }
        let under = [module, std::slice::from_ref(first)].concat();
        if self.modules.contains_key(&under) {
            return self.follow(&under, rest, steps);
        }
        for glob in &here.globs {
            let found = self.follow(module, &[glob, path].concat(), steps);
            if found.as_ref().is_some_and(|found| !found.is_empty()) {
                return found;
            }
        }
        if rest.is_empty() {
            return None;
        }
        let root = std::slice::from_ref(first);
        if self.modules.contains_key(root) {
            self.follow(root, rest, steps)
        } else {
            Some(Vec::new())
        }
    }

    /// Refuses `path`, which `definition` of `name` names and
    /// [`Self::follow`] could not, when a type of the sources goes by its
    /// last name.
    fn unclear(&self, path: &[String], name: &str, definition: &Definition) -> Result<(), String> {
        let Some(last) = path.last() else {
            return Ok(());
        };
        let files: BTreeSet<String> = self
            .modules
            .values()
            .filter_map(|module| module.defined.get(last))
            .flatten()
            .map(|definition| definition.file.display().to_string())
            .collect();
        if files.is_empty() {
            return Ok(());
        }
        Err(format!(
            "`{name}` in {} is of what a window and coxd say, and names `{}`, which \
             build.rs cannot tell from the `{last}` of {}: name it there by a `use` \
             or by its path, so that `COX_PROTOCOL` is of the right one",
            definition.file.display(),
            path.join("::"),
            files.into_iter().collect::<Vec<_>>().join(", "),
        ))
    }
}

/// Adds to `paths` the types serde reads a type from or writes it as, as
/// `#[serde(from = "Written")]` among `attributes` says: what goes is
/// what they are.
fn stand_ins(attributes: &[Attribute], paths: &mut Vec<Vec<String>>) {
    for attribute in attributes {
        let syn::Meta::List(list) = &attribute.meta else {
            continue;
        };
        if !list.path.is_ident("serde") {
            continue;
        }
        let tokens: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
        for said in tokens.windows(3) {
            if let [
                TokenTree::Ident(key),
                TokenTree::Punct(is),
                TokenTree::Literal(ty),
            ] = said
                && is.as_char() == '='
                && (key == "from" || key == "try_from" || key == "into")
            {
                let ty: syn::LitStr =
                    syn::parse2(ty.to_token_stream()).expect("serde is told a type in a string");
                let ty: syn::Type = ty.parse().expect("serde is told a type");
                self::paths(ty.to_token_stream(), paths);
            }
        }
    }
}

/// Adds what the `use` of `tree` brings in to `module`, after the path
/// `before` it.
fn used(tree: &UseTree, before: &mut Vec<String>, module: &mut Module) {
    match tree {
        UseTree::Path(path) => {
            before.push(path.ident.to_string());
            used(&path.tree, before, module);
            before.pop();
        }
        UseTree::Name(name) => named(&name.ident, &name.ident, before, module),
        UseTree::Rename(rename) => named(&rename.ident, &rename.rename, before, module),
        UseTree::Glob(_) => module.globs.push(before.clone()),
        UseTree::Group(group) => {
            for tree in &group.items {
                used(tree, before, module);
            }
        }
    }
}

/// Adds the `use` of `name`, after the path `before` it, to `module`,
/// which calls it `called`. A `self` is the path before it.
fn named(name: &syn::Ident, called: &syn::Ident, before: &[String], module: &mut Module) {
    let mut path = before.to_vec();
    if name != "self" {
        path.push(name.to_string());
    }
    let called = if called == "self" {
        path.last().cloned().unwrap_or_default()
    } else {
        called.to_string()
    };
    module.used.entry(called).or_default().push(path);
}

/// Adds to `paths` each path among `tokens`, as `a::B` of `Vec<a::B>`,
/// by its names.
fn paths(tokens: TokenStream, paths: &mut Vec<Vec<String>>) {
    let mut path = Vec::new();
    let mut colons = 0;
    for token in tokens {
        match token {
            TokenTree::Ident(ident) => {
                if colons != 2 && !path.is_empty() {
                    paths.push(std::mem::take(&mut path));
                }
                path.push(ident.to_string());
                colons = 0;
            }
            TokenTree::Punct(punct) if punct.as_char() == ':' => colons += 1,
            other => {
                if !path.is_empty() {
                    paths.push(std::mem::take(&mut path));
                }
                colons = 0;
                if let TokenTree::Group(group) = other {
                    self::paths(group.stream(), paths);
                }
            }
        }
    }
    if !path.is_empty() {
        paths.push(path);
    }
}

/// The hash of the code of [`DAEMON`], each file by its path, in the order
/// of their paths: of a Rust file, its items but those only tests build,
/// without doc comments.
fn daemon() -> Hash {
    let mut hash = Hash::new();
    for file in files(DAEMON) {
        hash.feed(file.to_string_lossy().as_bytes());
        let bytes = fs::read(&file).expect("a source of coxd is readable");
        let parsed = file
            .extension()
            .is_some_and(|extension| extension == "rs")
            .then(|| syn::parse_file(std::str::from_utf8(&bytes).ok()?).ok())
            .flatten();
        let Some(parsed) = parsed else {
            hash.feed(&bytes);
            continue;
        };
        for item in parsed.items.iter().filter(|item| !tested(item)) {
            let mut code = String::new();
            undocumented(item.to_token_stream(), &mut code);
            hash.feed(code.as_bytes());
        }
    }
    hash
}

/// Writes `tokens` to `written`, a space between each, but for the doc
/// comments among them.
fn undocumented(tokens: TokenStream, written: &mut String) {
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Punct(punct) if punct.as_char() == '#' && tokens.peek().is_some_and(doc) => {
                tokens.next();
            }
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("", ""),
                };
                written.push_str(open);
                undocumented(group.stream(), written);
                written.push_str(close);
                written.push(' ');
            }
            other => {
                written.push_str(&other.to_string());
                written.push(' ');
            }
        }
    }
}

/// Whether `token`, after a `#`, is what a doc comment is made into:
/// `[doc = "..."]`.
fn doc(token: &TokenTree) -> bool {
    let TokenTree::Group(group) = token else {
        return false;
    };
    group.delimiter() == Delimiter::Bracket
        && matches!(
            group.stream().into_iter().next(),
            Some(TokenTree::Ident(ident)) if ident == "doc"
        )
}

/// Whether `item` is built only for tests, as `#[cfg(test)]` says.
fn tested(item: &Item) -> bool {
    let attributes: &[Attribute] = match item {
        Item::Mod(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        Item::Const(item) => &item.attrs,
        _ => &[],
    };
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && attribute
                .parse_args::<syn::Ident>()
                .is_ok_and(|ident| ident == "test")
    })
}

/// The files of `sources`, or under each that is a folder, in the order
/// of their paths, each watched for changes.
fn files(sources: &[&str]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for source in sources {
        println!("cargo::rerun-if-changed={source}");
        files_of(Path::new(source), &mut files);
    }
    files.sort();
    files
}

/// Adds `path` to `files`, or the files under it, if it is a folder.
fn files_of(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in fs::read_dir(path).expect("a source folder of coxd is readable") {
            files_of(
                &entry.expect("a source folder of coxd is readable").path(),
                files,
            );
        }
    } else {
        files.push(path.to_owned());
    }
}

/// The FNV-1a hash of what is fed to it.
struct Hash(u64);

impl Hash {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes.iter().chain(&[0]) {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rest of what [`SAID`] names, beside the `Hello` a test writes.
    const REST: &str = "pub struct ToDaemon; pub struct FromDaemon; pub const REVISION: u32 = 1;";

    /// The sources of `files`, each a module's path and its text, with
    /// `hello` and [`REST`] as [`WIRE`].
    fn sources(hello: &str, files: &[(&[&str], &str)]) -> Sources {
        let mut sources = Sources::default();
        let wire = format!("{hello} {REST}");
        for (module, text) in files.iter().copied().chain([(WIRE, wire.as_str())]) {
            let file = format!("{}.rs", module.join("/"));
            let module: Vec<String> = module.iter().map(|&part| part.to_owned()).collect();
            sources.read(&module, Path::new(&file), text);
        }
        sources
    }

    /// The paths of what `sources` say, but for [`SAID`]'s own.
    fn said(sources: &Sources) -> Vec<String> {
        let said = sources.said().expect("the sources are clear");
        said.into_iter()
            .map(|(path, _)| path)
            .filter(|path| !path.starts_with("coxd::daemon::wire::"))
            .collect()
    }

    /// Adds to `crates` the crates of Cox's own that the crate of
    /// `manifest` runs, by name: those its dependencies name that have a
    /// folder beside coxd's, and theirs in turn.
    fn run(manifest: &Path, crates: &mut BTreeSet<String>) {
        let text = fs::read_to_string(manifest).expect("a crate's manifest is readable");
        let mut depended = false;
        for line in text.lines().map(str::trim) {
            if let Some(table) = line.strip_prefix('[') {
                let table = table.trim_end_matches(']');
                depended = table.ends_with("dependencies") && !table.ends_with("dev-dependencies");
                continue;
            }
            let name = line.split(['=', '.', ' ']).next().unwrap_or_default();
            let of = Path::new("..").join(name).join("Cargo.toml");
            if depended && !name.is_empty() && of.is_file() && crates.insert(name.to_owned()) {
                run(&of, crates);
            }
        }
    }

    /// Adds to `paths` each path `tokens` build a file in by, as
    /// `include_str!("a.md")` does.
    fn built_in(tokens: TokenStream, paths: &mut Vec<String>) {
        let mut includes = false;
        for token in tokens {
            match token {
                TokenTree::Ident(ident) => {
                    includes = ident == "include_str" || ident == "include_bytes";
                }
                TokenTree::Punct(punct) if punct.as_char() == '!' => {}
                TokenTree::Group(group) => {
                    if includes {
                        paths.extend(start(group.stream()));
                    }
                    includes = false;
                    built_in(group.stream(), paths);
                }
                _ => includes = false,
            }
        }
    }

    /// The path `tokens` give `include_str!`: a string, or what a
    /// `concat!` starts with before what a macro fills in, as the folder
    /// of `concat!("../page", $at)`.
    fn start(tokens: TokenStream) -> Option<String> {
        let mut path = String::new();
        for token in tokens {
            match token {
                TokenTree::Literal(literal) => {
                    let literal: syn::LitStr = syn::parse2(literal.to_token_stream()).ok()?;
                    path.push_str(&literal.value());
                }
                TokenTree::Ident(ident) if ident == "concat" => {}
                TokenTree::Punct(punct) if matches!(punct.as_char(), '!' | ',') => {}
                TokenTree::Group(group) => {
                    path.push_str(&start(group.stream())?);
                    break;
                }
                _ => break,
            }
        }
        (!path.is_empty()).then_some(path)
    }

    #[test]
    fn a_path_built_in_is_found_whole_or_by_its_start() {
        let code = "const A: &str = include_str!(\"a/b.md\");
             macro_rules! page { ($at:literal) => { (include_bytes!(concat!(\"../page\", $at)), 1) }; }
             fn read() { std::fs::read(\"c.md\"); }";
        let mut paths = Vec::new();
        built_in(code.parse().expect("the code is Rust"), &mut paths);
        assert_eq!(paths, ["a/b.md", "../page"]);
    }

    #[test]
    fn a_crate_coxd_runs_is_of_what_coxd_does() {
        let mut crates = BTreeSet::new();
        run(Path::new("Cargo.toml"), &mut crates);
        assert!(crates.contains("cox-core"), "{crates:?}");
        let left_out: Vec<String> = crates
            .iter()
            .flat_map(|name| [format!("../{name}/src"), format!("../{name}/Cargo.toml")])
            .filter(|source| !DAEMON.contains(&source.as_str()))
            .collect();
        assert_eq!(
            left_out, [""; 0],
            "coxd runs these, so `DAEMON` is to name them: a change to one changes what coxd does"
        );
    }

    #[test]
    fn a_file_built_into_coxd_is_of_what_coxd_does() {
        let whole = |path: &Path| path.canonicalize().expect("what coxd is built of is there");
        let sources: Vec<PathBuf> = DAEMON
            .iter()
            .map(|source| whole(Path::new(source)))
            .collect();
        let parsed: Vec<(PathBuf, syn::File)> = files(DAEMON)
            .into_iter()
            .filter(|file| file.extension().is_some_and(|extension| extension == "rs"))
            .filter_map(|file| {
                let parsed = syn::parse_file(&fs::read_to_string(&file).ok()?).ok()?;
                Some((file, parsed))
            })
            .collect();
        // The files of `#[cfg(test)] mod tests;`, which only tests build.
        let mut only_tested = Vec::new();
        for (file, parsed) in &parsed {
            let under = match file.file_stem().and_then(|stem| stem.to_str()) {
                Some("lib" | "main" | "mod") => file.with_file_name(""),
                _ => file.with_extension(""),
            };
            for item in parsed.items.iter().filter(|item| tested(item)) {
                if let Item::Mod(module) = item {
                    only_tested.push(under.join(format!("{}.rs", module.ident)));
                    only_tested.push(under.join(module.ident.to_string()));
                }
            }
        }
        let mut left_out = BTreeSet::new();
        for (file, parsed) in &parsed {
            if only_tested.iter().any(|tested| file.starts_with(tested)) {
                continue;
            }
            let mut paths = Vec::new();
            for item in parsed.items.iter().filter(|item| !tested(item)) {
                built_in(item.to_token_stream(), &mut paths);
            }
            let folder = file.parent().expect("a file is in a folder");
            for path in paths {
                let built_in = whole(&folder.join(&path));
                if !sources.iter().any(|source| built_in.starts_with(source)) {
                    left_out.insert(format!("{path} of {}", file.display()));
                }
            }
        }
        assert_eq!(
            left_out,
            BTreeSet::new(),
            "coxd is built with these, so `DAEMON` is to name them: a change to one changes what \
             coxd does"
        );
    }

    #[test]
    fn a_type_that_only_shares_a_name_with_one_said_is_not_said() {
        let sources = sources(
            "use crate::workflow::Ending; pub struct Hello { ending: Ending }",
            &[
                (&["coxd", "workflow"], "pub struct Ending { name: String }"),
                (
                    &["coxd", "map"],
                    "struct Ending { slot: Slot } struct Slot { chat: crate::daemon::Chat }",
                ),
                (&["coxd", "daemon"], "pub struct Chat;"),
            ],
        );
        assert_eq!(said(&sources), ["coxd::workflow::Ending"]);
    }

    #[test]
    fn a_name_is_followed_as_rust_reads_it() {
        let sources = sources(
            "use cox_core::store; use crate::chat::Sketch as From; use super::*;
             pub struct Hello { id: Option<store::ChatId>, from: Vec<From>, row: self::rows::Row, \
             kept: Kept<Of>, at: std::time::Instant }
             pub struct Kept<Of> { of: Of }
             mod rows { pub struct Row { state: super::State } }
             pub enum State { Idle }",
            &[
                (&["coxd", "daemon"], "pub struct Of; pub struct State;"),
                (&["coxd", "chat"], "pub struct Sketch; pub struct Row;"),
                (&["cox_core"], "pub use ids::*; mod inner { struct Of; }"),
                (&["cox_core", "store"], "pub use crate::ChatId;"),
                (
                    &["cox_core", "ids"],
                    "pub struct ChatId(u64); pub struct Instant;",
                ),
            ],
        );
        assert_eq!(
            said(&sources),
            [
                "cox_core::ids::ChatId",
                "coxd::chat::Sketch",
                "coxd::daemon::Of"
            ]
        );
    }

    #[test]
    fn a_type_serde_writes_another_as_is_said() {
        let sources = sources(
            "#[derive(Deserialize)] #[serde(rename_all = \"snake_case\", \
             try_from = \"crate::entry::Written\")] pub struct Hello { name: String }",
            &[(
                &["coxd", "entry"],
                "pub struct Written { kind: Kind } pub enum Kind { New }",
            )],
        );
        assert_eq!(
            said(&sources),
            ["coxd::entry::Kind", "coxd::entry::Written"]
        );
    }

    #[test]
    fn two_types_of_one_name_are_both_said_when_both_are_named() {
        let sources = sources(
            "pub struct Hello { told: cox_core::entry::Check, kept: crate::github::Check }",
            &[
                (&["cox_core", "entry"], "pub struct Check;"),
                (&["coxd", "github"], "pub struct Check;"),
            ],
        );
        assert_eq!(
            said(&sources),
            ["cox_core::entry::Check", "coxd::github::Check"]
        );
    }

    #[test]
    fn a_type_said_from_a_file_kept_apart_is_refused_and_its_namesake_is_not() {
        let peer = (
            &["cox_core", "peer"][..],
            "pub struct Written; pub struct Batch;",
        );
        let entry = (&["cox_core", "entry"][..], "pub struct Written;");
        let apart = |hello| {
            let sources = sources(hello, &[peer, entry]);
            let said = sources.said().expect("the sources are clear");
            super::apart(&said, &["cox_core/peer.rs"])
        };
        assert_eq!(
            apart("pub struct Hello { written: cox_core::entry::Written }"),
            Ok(())
        );
        let shared = apart("pub struct Hello { batch: cox_core::peer::Batch }")
            .expect_err("`Batch` is of the file kept apart");
        assert!(shared.contains("cox_core::peer::Batch"), "{shared}");
    }

    #[test]
    fn a_name_in_no_scope_that_a_type_goes_by_is_refused() {
        let sources = sources(
            "pub struct Hello { slot: Slot }",
            &[(&["coxd", "map"], "struct Slot;")],
        );
        let unclear = sources.said().err().expect("`Slot` is in no scope");
        assert!(
            unclear.contains("`Hello` in coxd/daemon/wire.rs") && unclear.contains("coxd/map.rs"),
            "{unclear}"
        );
    }
}
