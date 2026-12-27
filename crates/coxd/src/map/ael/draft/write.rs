//! The files of a C4 map, written from a plan: `.ael/`, which `ael`
//! reads, and `.cox/`, which holds what Cox adds, each in the layout
//! and the words the agent is told a map is written in (see `c4.md`
//! beside the tool `show_map`). The texts are of the plan alone, so the
//! same plan gives the same bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use super::facts::Facts;
use super::facts::known::snake;
use super::plan::{Around, Container, Line, Named, Plan, glob};
use crate::map::ael::{AEL, COX, GENERATED};

/// What every `.k` file of a draft starts with: a comment, which `ael`
/// and `kcl` read past, that tells a draft from a specification
/// somebody wrote.
pub(crate) const MARK: &str =
    "# Drafted by Cox's draft_map from the repository's files: a draft until somebody commits it.";

/// `said` between double quotes, as KCL and TOML both read it.
fn quoted(said: &str) -> String {
    let mut quoted = String::from('"');
    for c in said.chars() {
        match c {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            '\n' | '\r' | '\t' => quoted.push(' '),
            // KCL reads `${` as the start of what it works out.
            '{' if quoted.ends_with('$') => quoted.push_str(" {"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The module of `.ael/` for the repository `name`, which leaves out
/// `ignore`.
fn module(name: &str, ignore: &[String]) -> String {
    let mut text = format!(
        "[package]\nname = {}\nedition = \"v0.13.3\"\nversion = \"0.1.0\"\n\n[dependencies]\n\
         ael = {{ path = \".gen/ael\" }}\npacks = {{ path = \".gen/packs\" }}\n\n[ael]\n",
        quoted(name)
    );
    if ignore.is_empty() {
        text.push_str("ignore = []\n");
    } else {
        text.push_str("ignore = [\n");
        for glob in ignore {
            let _ = writeln!(text, "    {},", quoted(glob));
        }
        text.push_str("]\n");
    }
    text
}

/// The module of `.cox/` for the repository `name`, which depends on
/// the package `cox` of `version`, and its lock.
fn inserted(name: &str, version: &str) -> (String, String) {
    let module = format!(
        "[package]\nname = {}\nedition = \"v0.13.3\"\nversion = \"0.1.0\"\n\n[dependencies]\n\
         cox = {{ git = \"https://github.com/tennashi/cox\", tag = \"kcl-cox-v{version}\", \
         version = \"{version}\" }}\n",
        quoted(&format!("{name}_cox"))
    );
    let lock = format!(
        "[dependencies]\n  [dependencies.cox]\n    name = \"cox\"\n    full_name = \
         \"cox_{version}\"\n    version = \"{version}\"\n    url = \
         \"https://github.com/tennashi/cox\"\n    git_tag = \"kcl-cox-v{version}\"\n"
    );
    (module, lock)
}

/// The version of the package `cox` a draft depends on: the one every
/// map it writes reads with.
pub(crate) const PACKAGE: &str = "0.2.0";

/// The version of the package `cox` a draft with a library that is a
/// box depends on: the first that has the role `library`.
pub(crate) const PACKAGE_WITH_LIBRARIES: &str = "0.3.0";

/// What a component says beside its name.
#[derive(Default)]
struct Said<'p> {
    parent: Option<&'p str>,
    external: bool,
    runtime: Option<&'p str>,
    implements: Vec<&'p str>,
    uses: Vec<&'p Line>,
}

/// The component `named`, as a file of `.ael/` declares it.
fn component(named: &Named, said: &Said<'_>) -> String {
    let mut text = format!("ael.Component({}) {{\n", quoted(&named.id));
    if said.external {
        text.push_str("    external = True\n");
    }
    if let Some(parent) = said.parent {
        let _ = writeln!(text, "    parent = ref.component({})", quoted(parent));
    }
    let _ = writeln!(text, "    title = {}", quoted(&named.title));
    let _ = writeln!(text, "    statement = {}", quoted(&named.statement));
    if let Some(runtime) = said.runtime {
        let _ = writeln!(text, "    runtime = {}", quoted(runtime));
    }
    if !said.implements.is_empty() {
        let implements = said.implements.iter();
        let implements = implements.map(|id| format!("ref.interface({})", quoted(id)));
        let implements: Vec<String> = implements.collect();
        let _ = writeln!(text, "    implements = [{}]", implements.join(", "));
    }
    let used = |line: &Line| {
        let via = line.via.as_ref();
        let via = via.map_or_else(String::new, |via| {
            format!(", via = [ref.interface({})]", quoted(via))
        });
        format!(
            "ael.Use(ref.component({})) {{ purpose = {}{via} }}",
            quoted(&line.to),
            quoted(&line.purpose)
        )
    };
    match said.uses.as_slice() {
        [] => {}
        [alone] => {
            let _ = writeln!(text, "    uses = [{}]", used(alone));
        }
        several => {
            text.push_str("    uses = [\n");
            for line in several {
                let _ = writeln!(text, "        {}", used(line));
            }
            text.push_str("    ]\n");
        }
    }
    text.push_str("}\n");
    text
}

/// The files `owner` owns, as a file of `.ael/` binds them.
fn bound(facts: &Facts, owner: &str, owns: &[String]) -> String {
    let globs = owns
        .iter()
        .map(|path| format!("impl.glob({})", quoted(&glob(facts, path))));
    let globs: Vec<String> = globs.collect();
    format!(
        "impl.Bind(ref.component({})) {{ owns = [{}] }}\n",
        quoted(owner),
        globs.join(", ")
    )
}

/// A file of `.ael/` that holds `blocks`, under the imports they use.
fn source(blocks: &[String]) -> String {
    let body = blocks.join("\n");
    let mut text = format!("{MARK}\nimport ael\n");
    if body.contains("impl.") {
        text.push_str("import ael.impl\n");
    }
    if body.contains("ref.") {
        text.push_str("import ael.ref\n");
    }
    text.push('\n');
    text.push_str(&body);
    text
}

/// What `.cox/c4.k` says of `plan`: what each component is and where it
/// runs, and what crosses each interface.
fn roles(plan: &Plan) -> String {
    let mut text = format!("{MARK}\nimport cox\n\n");
    let target = |id: &str| format!("cox.component({})", quoted(id));
    let _ = writeln!(
        text,
        "cox.C4Role({}) {{ role = \"system\" }}",
        target(&plan.system.id)
    );
    for around in &plan.around {
        let Around {
            named,
            person,
            icon,
        } = around;
        let role = if *person { "person" } else { "external" };
        let icon = icon.as_deref().or((!person).then_some("globe"));
        let icon = icon.map_or_else(String::new, |icon| format!(", icon = {}", quoted(icon)));
        let _ = writeln!(
            text,
            "cox.C4Role({}) {{ role = \"{role}\"{icon} }}",
            target(&named.id)
        );
    }
    for library in &plan.libraries {
        let _ = writeln!(
            text,
            "cox.C4Role({}) {{ role = \"library\" }}",
            target(&library.named.id)
        );
    }
    for container in &plan.containers {
        let _ = write!(
            text,
            "\ncox.C4Role({}) {{\n    role = \"container\"\n    icon = {}\n    place = {}\n    \
             place_name = {}\n}}\n",
            target(&container.named.id),
            quoted(&container.icon),
            quoted(&container.place.0),
            quoted(&container.place.1)
        );
    }
    for interface in &plan.interfaces {
        let Some(from) = interface.callers.iter().next() else {
            continue;
        };
        let _ = write!(
            text,
            "\ncox.BoundaryProfile(cox.interface({})) {{\n    from_comp = {}\n    to_comp = {}\n    \
             direction = {}\n    sync = {}\n",
            quoted(&interface.named.id),
            target(from),
            target(&interface.to),
            quoted(&interface.direction),
            quoted(&interface.sync)
        );
        if interface.irreversible {
            text.push_str("    irreversible = True\n");
        }
        if let Some(protocol) = &interface.protocol {
            let _ = writeln!(text, "    protocol = {}", quoted(protocol));
        }
        text.push_str("}\n");
    }
    text
}

/// The file of `.ael/` that holds the libraries of `plan` that are
/// boxes, each a component of the system with the files it owns and the
/// libraries it uses: none for a plan with no such library.
fn libraries(facts: &Facts, plan: &Plan) -> Option<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut binds = String::new();
    for library in &plan.libraries {
        let uses = plan.lines.iter();
        let said = Said {
            parent: Some(&plan.system.id),
            uses: uses.filter(|line| line.from == library.named.id).collect(),
            ..Said::default()
        };
        blocks.push(component(&library.named, &said));
        if !library.owns.is_empty() {
            binds.push_str(&bound(facts, &library.named.id, &library.owns));
        }
    }
    if !binds.is_empty() {
        blocks.push(binds);
    }
    (!blocks.is_empty()).then(|| source(&blocks))
}

/// Puts into `files` the file of the parts of each container of `plan`
/// that has some: each part a component of the container with the
/// folders it owns, which says what it uses of the other parts and of
/// the libraries that are boxes.
fn parted(facts: &Facts, plan: &Plan, files: &mut BTreeMap<String, String>) {
    let libraries: BTreeSet<&str> = (plan.libraries.iter())
        .map(|library| library.named.id.as_str())
        .collect();

    for (container, parts) in &plan.parts {
        let mut blocks: Vec<String> = Vec::new();
        let mut binds = String::new();
        let own: BTreeSet<&str> = parts.iter().map(|part| part.named.id.as_str()).collect();
        for part in parts {
            let said = Said {
                parent: Some(container),
                uses: (plan.lines.iter())
                    .filter(|line| line.from == part.named.id)
                    .filter(|line| {
                        own.contains(line.to.as_str()) || libraries.contains(line.to.as_str())
                    })
                    .collect(),
                ..Said::default()
            };
            blocks.push(component(&part.named, &said));
            binds.push_str(&bound(facts, &part.named.id, &part.folders));
        }
        blocks.push(binds);
        files.insert(format!("{PARTS}/{container}.k"), source(&blocks));
    }
}

/// The files of the map of `plan`, of the repository whose facts are
/// `facts`: each by its path from the repository's root, with its text.
pub(crate) fn files(facts: &Facts, plan: &Plan) -> BTreeMap<String, String> {
    let name = snake(&facts.name);
    let name = if name.is_empty() {
        "repository".to_owned()
    } else {
        name
    };
    let system = plan.system.id.as_str();
    let uses =
        |from: &str| -> Vec<&Line> { plan.lines.iter().filter(|line| line.from == from).collect() };
    let implements = |id: &str| -> Vec<&str> {
        let answered = plan
            .interfaces
            .iter()
            .filter(|interface| interface.to == id);
        answered
            .map(|interface| interface.named.id.as_str())
            .collect()
    };
    let mut files = BTreeMap::new();
    let ignore: Vec<String> = plan.ignore.iter().map(|path| glob(facts, path)).collect();
    files.insert(".ael/kcl.mod".to_owned(), module(&name, &ignore));
    files.insert(".ael/.gitignore".to_owned(), ".gen/\n".to_owned());

    let mut around = vec![component(&plan.system, &Said::default())];
    for one in &plan.around {
        let said = Said {
            external: true,
            implements: implements(&one.named.id),
            uses: uses(&one.named.id),
            ..Said::default()
        };
        around.push(component(&one.named, &said));
    }
    files.insert(".ael/system.k".to_owned(), source(&around));

    let mut inside: Vec<String> = Vec::new();
    for container in &plan.containers {
        let Container { named, runtime, .. } = container;
        let said = Said {
            parent: Some(system),
            runtime: runtime.as_deref(),
            implements: implements(&named.id),
            uses: uses(&named.id),
            ..Said::default()
        };
        inside.push(component(named, &said));
    }
    for interface in &plan.interfaces {
        inside.push(format!(
            "ael.Interface({}) {{\n    title = {}\n    statement = {}\n    mechanism = {}\n}}\n",
            quoted(&interface.named.id),
            quoted(&interface.named.title),
            quoted(&interface.named.statement),
            quoted(&interface.mechanism)
        ));
    }
    let mut binds = String::new();
    if !plan.system_owns.is_empty() {
        binds.push_str(&bound(facts, system, &plan.system_owns));
    }
    let owning = plan
        .containers
        .iter()
        .filter(|container| !container.owns.is_empty());
    for container in owning {
        binds.push_str(&bound(facts, &container.named.id, &container.owns));
    }
    if !binds.is_empty() {
        inside.push(binds);
    }
    if !inside.is_empty() {
        files.insert(".ael/containers.k".to_owned(), source(&inside));
    }

    if let Some(shared) = libraries(facts, plan) {
        files.insert(".ael/libraries.k".to_owned(), shared);
    }
    parted(facts, plan, &mut files);

    let version = if plan.libraries.is_empty() {
        PACKAGE
    } else {
        PACKAGE_WITH_LIBRARIES
    };
    let (module, lock) = inserted(&name, version);
    files.insert(".cox/kcl.mod".to_owned(), module);
    files.insert(".cox/kcl.mod.lock".to_owned(), lock);
    files.insert(".cox/c4.k".to_owned(), roles(plan));
    files
}

/// The folder of the parts' files, from the repository's root.
const PARTS: &str = ".ael/parts";

/// What is in the way of a draft at `at`, `path` from the folder of the
/// specification, which the agent knows as `within`, a folder of a map
/// or one under it: a symbolic link, which would lead what is written or
/// removed out of the folder, or a `.k` file that does not start with
/// [`MARK`], which is somebody's work. `marked` counts the files that
/// do. What `ael` generates is its own.
fn foreign_in(
    at: &Path,
    path: &str,
    within: &str,
    marked: &mut usize,
) -> std::io::Result<Option<String>> {
    let link = |path: &str| {
        format!(
            "`{path}` is a symbolic link, and `draft_map` writes and removes files only in \
             folders of {within} itself, never where a link leads: put the folder it \
             stands for in its place, or take it away, and call again"
        )
    };
    let kind = std::fs::symlink_metadata(at)?.file_type();
    if kind.is_symlink() {
        return Ok(Some(link(path)));
    }
    if !kind.is_dir() {
        return Ok(Some(format!(
            "`{path}` is a file where the map's folder would be: take it away and call again"
        )));
    }
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(at)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        entries.push((name, entry.file_type()?, entry.path()));
    }
    entries.sort_by(|one, other| one.0.cmp(&other.0));
    for (name, kind, file) in entries {
        let below = format!("{path}/{name}");
        if kind.is_symlink() {
            return Ok(Some(link(&below)));
        }
        if kind.is_dir() {
            let generated = path == AEL && name == GENERATED;
            let found = if generated {
                None
            } else {
                foreign_in(&file, &below, within, marked)?
            };
            if found.is_some() {
                return Ok(found);
            }
        } else if kcl(&name) {
            let text = std::fs::read(file)?;
            if !text.starts_with(MARK.as_bytes()) {
                return Ok(Some(format!(
                    "`{below}` is no draft of `draft_map`'s, which starts each file it writes \
                     with a comment that says so: somebody wrote it, and a draft would write \
                     over their work, which Git does not track and could not bring back. Change \
                     that specification with the prompt `make_map`; or, when the human says it \
                     is to go, move `{AEL}/` and `{COX}/` away and call again"
                )));
            }
            *marked += 1;
        }
    }
    Ok(None)
}

/// Whether the file named `name` is one of KCL, which a specification
/// is written in.
fn kcl(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|ext| ext == "k")
}

/// Why the folders of a map in `root`, which the agent knows as
/// `within`, are not a draft's to write over: see [`foreign_in`], and a
/// folder that is there with no file a draft wrote is somebody's too.
/// None for folders that are not there yet, and for those an earlier
/// draft wrote.
pub(crate) fn foreign(root: &Path, within: &str) -> Option<String> {
    for path in [AEL, COX] {
        let at = root.join(path);
        if matches!(std::fs::symlink_metadata(&at), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
        {
            continue;
        }
        let mut marked = 0;
        match foreign_in(&at, path, within, &mut marked) {
            Ok(None) if marked > 0 => {}
            Ok(None) => {
                return Some(format!(
                    "`{path}/` is in {within} and holds no file `draft_map` wrote: \
                     somebody made it, and a draft would write over their work, which Git \
                     does not track and could not bring back. Change that specification with \
                     the prompt `make_map`; or, when the human says it is to go, move \
                     `{AEL}/` and `{COX}/` away and call again"
                ));
            }
            Ok(Some(why)) => return Some(why),
            Err(error) => {
                return Some(format!(
                    "`{path}/` could not be read, and `draft_map` writes only where it sees \
                     that it writes over nobody's work: {error}"
                ));
            }
        }
    }
    None
}

/// What a file is named while it is written, after its own name.
const WRITING: &str = ".drafting";

/// Writes `files`, each by its path from `root`, making the folders
/// they are in, and removes the `.k` files of `.ael/` and of its parts
/// that an earlier draft wrote and `files` has no more. Each file is
/// written whole under another name first, and takes its own name only
/// once all are written, so that a file that cannot be written leaves
/// an earlier draft as it was. It is for folders [`foreign`] finds
/// nothing in the way in.
///
/// # Errors
///
/// The file or folder that could not be written or removed. Nothing of
/// an earlier draft is changed where a file could not be written.
pub(crate) fn write(root: &Path, files: &BTreeMap<String, String>) -> std::io::Result<()> {
    let named = |path: &String| (root.join(format!("{path}{WRITING}")), root.join(path));
    let staged = files.iter().try_for_each(|(path, text)| {
        let (writing, file) = named(path);
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(writing, text)
    });
    if let Err(error) = staged {
        for path in files.keys() {
            // One that was never written is not there to remove.
            let _ = std::fs::remove_file(named(path).0);
        }
        return Err(error);
    }
    for path in files.keys() {
        let (writing, file) = named(path);
        std::fs::rename(writing, file)?;
    }
    for folder in [AEL, PARTS] {
        let Ok(earlier) = std::fs::read_dir(root.join(folder)) else {
            continue;
        };
        for one in earlier {
            let one = one?;
            let name = one.file_name();
            let name = name.to_string_lossy();
            if kcl(&name) && !files.contains_key(&format!("{folder}/{name}")) {
                std::fs::remove_file(one.path())?;
            }
        }
    }
    Ok(())
}
