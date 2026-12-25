//! The images and the compose services of a repository: each stage of a
//! Dockerfile that starts something, and each service of a compose
//! file, with the program it runs where the files give evidence of it.

use super::{
    Deployment, DeploymentKind, Package, Program, StoreSource, StoreTrace, Tree, base, folder,
    join, key_of, known, within,
};

/// A stage of a Dockerfile.
#[derive(Default)]
struct Stage {
    name: Option<String>,
    /// Where its commands run, from the image's root.
    workdir: String,
    builds: Vec<String>,
    entrypoint: Vec<String>,
    command: Vec<String>,
    /// The line it says what it starts at.
    line: usize,
}

/// Whether the file `path` is a Dockerfile.
fn is_dockerfile(path: &str) -> bool {
    let name = base(path);
    let lower = name.to_ascii_lowercase();
    name == "Dockerfile"
        || (name.starts_with("Dockerfile.") && !lower.ends_with(".dockerignore"))
        || lower.ends_with(".dockerfile")
}

/// The words of what an instruction starts: of a JSON list, or of a
/// line for a shell.
fn started(said: &str) -> Vec<String> {
    let listed = serde_json::from_str::<Vec<String>>(said.trim());
    listed.unwrap_or_else(|_| said.split_whitespace().map(str::to_owned).collect())
}

/// The stages of the Dockerfile `text`.
fn stages(text: &str) -> Vec<Stage> {
    let mut stages: Vec<Stage> = Vec::new();
    let mut whole = String::new();
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if whole.is_empty() && line.starts_with('#') {
            continue;
        }
        if let Some(more) = line.strip_suffix('\\') {
            whole.push_str(more);
            whole.push(' ');
            continue;
        }
        whole.push_str(line);
        let said = std::mem::take(&mut whole);
        let (instruction, rest) = said.split_once(char::is_whitespace).unwrap_or((&said, ""));
        let rest = rest.trim();
        if instruction.eq_ignore_ascii_case("FROM") {
            let mut words = rest.split_whitespace();
            let from = words
                .find(|word| !word.starts_with("--"))
                .unwrap_or_default();
            let named = words
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case("AS"));
            let name = named.then(|| words.next().map(str::to_owned)).flatten();
            // A stage made from another starts where that one stands.
            let base = stages
                .iter()
                .find(|stage| stage.name.as_deref() == Some(from));
            let workdir = base.map_or_else(String::new, |base| base.workdir.clone());
            stages.push(Stage {
                name,
                workdir,
                ..Stage::default()
            });
            continue;
        }
        let Some(stage) = stages.last_mut() else {
            continue;
        };
        match instruction.to_ascii_uppercase().as_str() {
            "WORKDIR" => {
                stage.workdir = if rest.starts_with('/') {
                    join("", rest)
                } else {
                    join(&stage.workdir, rest)
                };
            }
            "RUN" => stage.builds.push(rest.to_owned()),
            "ENTRYPOINT" => {
                stage.entrypoint = started(rest);
                stage.line = at + 1;
            }
            "CMD" => {
                stage.command = started(rest);
                stage.line = stage.line.max(at + 1);
            }
            _ => {}
        }
    }
    stages
}

/// The program of `programs` an image runs, by the evidence its
/// Dockerfile gives: the package its file is in, the package its
/// commands run in, the program it starts by name, or the one its build
/// names.
fn runs(
    file: &str,
    stage: &Stage,
    builds: &[&str],
    packages: &[Package],
    programs: &[Program],
) -> Option<String> {
    let of_package = |dir: &str| {
        let mut own = programs.iter().filter(|program| program.package == dir);
        let root = own.clone().find(|program| program.key == key_of(dir));
        let alone = own.next().filter(|_| own.next().is_none());
        root.or(alone).map(|program| program.key.clone())
    };
    let at = folder(file);
    let holding = packages.iter().filter(|package| {
        !package.dir.is_empty() && (package.dir == at || within(&package.dir, file))
    });
    let holding = holding.max_by_key(|package| package.dir.len());
    if let Some(found) = holding.and_then(|package| of_package(&package.dir)) {
        return Some(found);
    }
    let standing = packages.iter().filter(|package| {
        let dir = package.dir.as_str();
        !dir.is_empty() && (stage.workdir == dir || stage.workdir.ends_with(&format!("/{dir}")))
    });
    let standing = standing.max_by_key(|package| package.dir.len());
    if let Some(found) = standing.and_then(|package| of_package(&package.dir)) {
        return Some(found);
    }
    let alone = |mut found: Vec<&Program>| {
        found.dedup_by(|one, other| one.key == other.key);
        (found.len() == 1).then(|| found[0].key.clone())
    };
    let started = stage.entrypoint.first().or(stage.command.first());
    let started = started.map(|word| base(word));
    let by_name = programs
        .iter()
        .filter(|program| Some(program.name.as_str()) == started);
    if let Some(found) = alone(by_name.collect()) {
        return Some(found);
    }
    let built = programs.iter().filter(|program| {
        builds.iter().any(|build| {
            let compiles = build.contains("go build") || build.contains("cargo ");
            compiles
                && build.split_whitespace().any(|word| {
                    let word = word.trim_start_matches("./");
                    word.contains('/') && program.key.ends_with(word) || word == program.name
                })
        })
    });
    alone(built.collect())
}

/// The images of `tree`: each stage of a Dockerfile that starts
/// something.
pub(super) fn read(tree: &Tree<'_>, packages: &[Package], programs: &[Program]) -> Vec<Deployment> {
    let mut images = Vec::new();
    for file in tree.files.iter().filter(|file| is_dockerfile(file)) {
        let Some(text) = tree.text(file) else {
            continue;
        };
        let stages = stages(&text);
        let builds: Vec<&str> = (stages.iter())
            .flat_map(|stage| stage.builds.iter().map(String::as_str))
            .collect();
        let last = stages.len().saturating_sub(1);
        for (nth, stage) in stages.iter().enumerate() {
            if stage.entrypoint.is_empty() && stage.command.is_empty() {
                continue;
            }
            let at = folder(file);
            let named = stage.name.clone();
            let key = match (&named, nth == last) {
                (Some(name), _) => format!("{file}#{name}"),
                (None, true) => file.clone(),
                (None, false) => format!("{file}#{nth}"),
            };
            let name = named.unwrap_or_else(|| base(at).to_owned());
            let args = stage.entrypoint.iter().chain(&stage.command);
            images.push(Deployment {
                key,
                name: if name.is_empty() {
                    "image".to_owned()
                } else {
                    name
                },
                source: format!("{file}:{}", stage.line),
                kind: DeploymentKind::Image,
                program: runs(file, stage, &builds, packages, programs),
                args: args.cloned().collect(),
                development: known::development(file),
                prepares: false,
                starts: None,
            });
        }
    }
    images
}

/// Whether the file `path` is a compose file.
fn is_compose(path: &str) -> bool {
    let name = base(path).to_ascii_lowercase();
    let yaml = super::ends(&name, "yml") || super::ends(&name, "yaml");
    yaml && (name.starts_with("compose") || name.starts_with("docker-compose"))
}

/// A service of a compose file.
#[derive(Default)]
struct Service {
    name: String,
    line: usize,
    image: String,
    /// The folder its image is built from, and the Dockerfile there.
    context: Option<String>,
    dockerfile: Option<String>,
    command: Vec<String>,
}

/// How far the line `line` of YAML is indented, and what it says after
/// that, without its comment: what follows a `#` that starts the line
/// or stands after a space, outside quotes.
fn indented(line: &str) -> (usize, &str) {
    let said = line.trim_start();
    let mut quote = None;
    let mut spaced = true;
    let mut end = said.len();
    for (at, c) in said.char_indices() {
        match (quote, c) {
            (None, '#') if spaced => {
                end = at;
                break;
            }
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), c) if c == open => quote = None,
            _ => {}
        }
        spaced = c.is_whitespace();
    }
    (line.len() - said.len(), said[..end].trim_end())
}

/// What a line of YAML gives the key `key`, if it is of that key.
fn given<'l>(said: &'l str, key: &str) -> Option<&'l str> {
    let value = said.strip_prefix(key)?.strip_prefix(':')?;
    Some(value.trim().trim_matches(['"', '\'']))
}

/// The services of the compose file `text`: what is one step inside its
/// `services:`, each with what the lines inside it give.
fn services(text: &str) -> Vec<Service> {
    let mut services: Vec<Service> = Vec::new();
    // The indentation of `services:`, then of each service's name.
    let mut inside: Option<usize> = None;
    let mut names: Option<usize> = None;
    let mut building = false;
    for (at, line) in text.lines().enumerate() {
        let (depth, said) = indented(line);
        if said.is_empty() {
            continue;
        }
        let Some(top) = inside else {
            if said == "services:" {
                inside = Some(depth);
            }
            continue;
        };
        if depth <= top {
            inside = (said == "services:").then_some(depth);
            names = None;
            continue;
        }
        let names = *names.get_or_insert(depth);
        if depth == names {
            // A service's name may have an anchor after it, and what
            // is merged into the services names none.
            if let Some((name, _)) = said.split_once(':').filter(|(name, _)| *name != "<<") {
                services.push(Service {
                    name: name.trim().trim_matches(['"', '\'']).to_owned(),
                    line: at + 1,
                    ..Service::default()
                });
            }
            building = false;
            continue;
        }
        let Some(service) = services.last_mut() else {
            continue;
        };
        if let Some(image) = given(said, "image") {
            image.clone_into(&mut service.image);
        } else if let Some(build) = given(said, "build") {
            building = build.is_empty();
            if !building {
                service.context = Some(build.to_owned());
            }
        } else if let Some(command) = given(said, "command") {
            service.command = started(command);
        } else if building && let Some(context) = given(said, "context") {
            service.context = Some(context.to_owned());
        } else if building && let Some(dockerfile) = given(said, "dockerfile") {
            service.dockerfile = Some(dockerfile.to_owned());
        }
    }
    services
}

/// Adds the services of the compose files of `tree` to `deployments`,
/// each with the program the image it builds runs, and to `stores` each
/// that is a store by its image and is not a developer's.
pub(super) fn compose(
    tree: &Tree<'_>,
    packages: &[Package],
    programs: &[Program],
    deployments: &mut Vec<Deployment>,
    stores: &mut Vec<StoreTrace>,
) {
    let mut found = Vec::new();
    for file in tree.files.iter().filter(|file| is_compose(file)) {
        let Some(text) = tree.text(file) else {
            continue;
        };
        let at = folder(file);
        for service in services(&text) {
            let stands_in = [service.image.as_str(), service.name.as_str()];
            let stands_in = stands_in.iter().any(|said| said.contains("emulator"))
                || service.command.iter().any(|word| word == "emulators");
            let development = known::development(file) || stands_in;
            let key = format!("{file}#{}", service.name);
            let context = service.context.as_ref().map(|context| join(at, context));
            let built = context.as_ref().map(|context| {
                let dockerfile = service.dockerfile.as_deref().unwrap_or("Dockerfile");
                join(context, dockerfile)
            });
            let of_image = built.and_then(|built| {
                let mut images = deployments.iter().filter(|image| {
                    let file = image.source.rsplit_once(':').map(|(file, _)| file);
                    image.kind == DeploymentKind::Image && file == Some(built.as_str())
                });
                images.next_back().and_then(|image| image.program.clone())
            });
            let of_context = || {
                let context = context.as_ref()?;
                let package = packages.iter().find(|package| package.dir == *context)?;
                let root = programs.iter().find(|program| program.key == package.dir);
                root.map(|program| program.key.clone())
            };
            if let Some((kind, engine)) = known::image(&service.image)
                && !development
            {
                stores.push(StoreTrace {
                    key: key.clone(),
                    kind,
                    engine: engine.to_owned(),
                    source: StoreSource::Infra {
                        path: file.clone(),
                        line: service.line,
                        name: service.name.clone(),
                        within: base(at).to_owned(),
                    },
                });
                continue;
            }
            found.push(Deployment {
                key,
                name: service.name,
                source: format!("{file}:{}", service.line),
                kind: DeploymentKind::ComposeService,
                program: of_image.or_else(of_context),
                args: service.command,
                development,
                prepares: false,
                starts: None,
            });
        }
    }
    deployments.extend(found);
}
