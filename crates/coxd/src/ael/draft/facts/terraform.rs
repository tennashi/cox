//! The infrastructure a repository's Terraform files declare: the
//! services, jobs and schedules a program runs as, the stores, and the
//! services outside the system, each by its resource's type (see
//! [`known::resource`]). A small scanner reads the resources: their
//! types, labels, names and arguments, and nothing it would have to
//! evaluate.

use std::collections::BTreeMap;

use super::known::{self, Known};
use super::{
    Deployment, DeploymentKind, Found, OutsideKind, Program, ProgramKind, StoreSource, StoreTrace,
    Tree, base, folder,
};

/// A resource as a file declares it.
struct Resource {
    kind: String,
    label: String,
    line: usize,
    /// The name it is given, where that is said in so many words: what
    /// is worked out is left out of it.
    name: String,
    /// The words of its `args`, those said in so many words.
    args: Vec<String>,
    body: String,
}

/// The words between double quotes in `said`.
fn quoted(said: &str) -> Vec<String> {
    let mut quoted = Vec::new();
    let mut rest = said;
    while let Some(from) = rest.find('"') {
        let Some(to) = rest[from + 1..].find('"') else {
            break;
        };
        quoted.push(rest[from + 1..from + 1 + to].to_owned());
        rest = &rest[from + to + 2..];
    }
    quoted
}

/// `said` without what Terraform works out inside `${` and `}`.
fn literal(said: &str) -> String {
    let mut literal = String::new();
    let mut rest = said;
    while let Some(from) = rest.find("${") {
        literal.push_str(&rest[..from]);
        let to = rest[from..]
            .find('}')
            .map_or(rest.len(), |to| from + to + 1);
        rest = &rest[to..];
    }
    literal.push_str(rest);
    literal
}

/// What of a file is no code of its own, as its lines are read: a
/// comment between `/*` and `*/`, and a text that runs to the line that
/// is its end mark alone.
#[derive(Default)]
struct Aside {
    commented: bool,
    until: Option<String>,
}

impl Aside {
    /// How many more blocks and lists the line `line` opens than it
    /// closes, outside its strings, its comments and such a text; none
    /// for a line that is all inside one, which is also told.
    fn opened(&mut self, line: &str) -> (i32, bool) {
        if let Some(end) = &self.until {
            if line.trim() == end {
                self.until = None;
            }
            return (0, true);
        }
        let aside = self.commented;
        let mut depth = 0;
        let mut string = false;
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            let mut step = c.len_utf8();
            if self.commented {
                if rest.starts_with("*/") {
                    self.commented = false;
                    step = 2;
                }
            } else if string {
                match c {
                    '\\' => step += rest[step..].chars().next().map_or(0, char::len_utf8),
                    '"' => string = false,
                    _ => {}
                }
            } else if c == '#' || rest.starts_with("//") {
                break;
            } else if rest.starts_with("/*") {
                self.commented = true;
                step = 2;
            } else if let Some(mark) = rest.strip_prefix("<<") {
                let mark = mark.strip_prefix('-').unwrap_or(mark);
                let named = mark.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                let mark = &mark[..named.unwrap_or(mark.len())];
                if !mark.is_empty() {
                    self.until = Some(mark.to_owned());
                    break;
                }
            } else {
                match c {
                    '"' => string = true,
                    '{' | '[' | '(' => depth += 1,
                    '}' | ']' | ')' => depth -= 1,
                    _ => {}
                }
            }
            rest = &rest[step..];
        }
        (depth, aside && self.commented)
    }
}

/// The resources the Terraform file `text` declares.
fn resources(text: &str) -> Vec<Resource> {
    let mut resources: Vec<Resource> = Vec::new();
    let mut depth = 0;
    let mut inside = false;
    // How deep the list of `args` being read started, while one is.
    let mut listing: Option<i32> = None;
    let mut aside = Aside::default();
    for (at, line) in text.lines().enumerate() {
        let said = line.trim();
        let (opened, apart) = aside.opened(line);
        if apart {
            continue;
        }
        if depth == 0 {
            inside = false;
            if let Some(declared) = said.strip_prefix("resource ") {
                let named = quoted(declared);
                if let [kind, label] = named.as_slice() {
                    inside = true;
                    resources.push(Resource {
                        kind: kind.clone(),
                        label: label.clone(),
                        line: at + 1,
                        name: String::new(),
                        args: Vec::new(),
                        body: String::new(),
                    });
                }
            }
        } else if inside && let Some(resource) = resources.last_mut() {
            resource.body.push_str(said);
            resource.body.push('\n');
            let given = |key: &str| {
                let value = said.strip_prefix(key)?.trim_start().strip_prefix('=')?;
                Some(value.trim())
            };
            if depth == 1
                && resource.name.is_empty()
                && let Some(name) = given("name")
            {
                resource.name = quoted(name).first().map_or_else(String::new, |name| {
                    literal(name).trim_matches(['-', '_']).to_owned()
                });
            }
            if listing.is_none() && resource.args.is_empty() && given("args").is_some() {
                listing = Some(depth);
            }
            if listing.is_some() {
                resource
                    .args
                    .extend(quoted(said).iter().map(|word| literal(word)));
            }
        }
        depth += opened;
        if listing.is_some_and(|from| depth <= from) {
            listing = None;
        }
    }
    resources
}

/// The words of a name that say what is named only prepares another.
const PREPARES: [&str; 5] = ["migrate", "migration", "migrations", "seed", "seeds"];

/// The program of `eligible` whose name is among `words`, the words of
/// a name: the one named first, and at most length, when it is alone in
/// that.
fn named<'p>(eligible: &[&'p Program], words: &[String]) -> Option<&'p Program> {
    let at = |program: &Program| {
        let name = known::words(&program.name);
        let found = (!name.is_empty()).then(|| {
            words
                .windows(name.len())
                .position(|run| run == name.as_slice())
        });
        found.flatten().map(|at| (at, usize::MAX - name.len()))
    };
    let mut found: Vec<((usize, usize), &Program)> = (eligible.iter())
        .filter_map(|program| Some((at(program)?, *program)))
        .collect();
    found.sort_by_key(|(at, _)| *at);
    match found.as_slice() {
        [(_, alone)] => Some(alone),
        [(first, program), (second, _), ..] if first != second => Some(program),
        _ => None,
    }
}

/// Adds what the Terraform files of `tree` declare: to `deployments`
/// the services, jobs and schedules, each with the program of
/// `programs` its name, its label or its module's folder names; to
/// `stores` the stores; and to `outside` the services outside. What a
/// developer's stack declares is no store and nothing outside.
#[expect(clippy::too_many_lines, reason = "one kind of resource after another")]
pub(super) fn read(
    tree: &Tree<'_>,
    programs: &[Program],
    deployments: &mut Vec<Deployment>,
    stores: &mut Vec<StoreTrace>,
    outside: &mut Vec<Found>,
) {
    // A browser app is deployed as files: no service runs it, unless an
    // image is built of it.
    let eligible: Vec<&Program> = (programs.iter())
        .filter(|program| {
            let image = deployments.iter().any(|image| {
                image.kind == DeploymentKind::Image
                    && image.program.as_deref() == Some(program.key.as_str())
            });
            program.kind != ProgramKind::BrowserApp || image
        })
        .collect();
    let mut declared: Vec<Deployment> = Vec::new();
    // What each schedule names in its body, to find what it starts.
    let mut schedules: BTreeMap<String, (String, String)> = BTreeMap::new();
    for file in tree.files.iter().filter(|file| super::ends(file, "tf")) {
        let Some(text) = tree.text(file) else {
            continue;
        };
        let at = folder(file);
        let mut folders = file.split('/');
        let module = folders.find(|part| *part == "modules").and(folders.next());
        let within = module.unwrap_or(base(at));
        let development = known::development(file);
        for resource in resources(&text) {
            let key = format!("{file}#{}.{}", resource.kind, resource.label);
            let source = format!("{file}:{}", resource.line);
            let name = if resource.name.is_empty() {
                resource.label.clone()
            } else {
                resource.name.clone()
            };
            for known in known::resource(&resource.kind) {
                match known {
                    Known::Deployment(kind) => {
                        let says = [name.as_str(), resource.label.as_str(), within];
                        let program = says.iter().find_map(|said| {
                            named(&eligible, &known::words(said)).map(|found| found.key.clone())
                        });
                        let mut words = known::words(&name);
                        words.extend(resource.args.iter().flat_map(|word| known::words(word)));
                        let prepares = kind == DeploymentKind::Job
                            && words.iter().any(|word| PREPARES.contains(&word.as_str()));
                        if kind == DeploymentKind::Scheduled {
                            schedules.insert(key.clone(), (at.to_owned(), resource.body.clone()));
                        }
                        declared.push(Deployment {
                            key: key.clone(),
                            name: name.clone(),
                            source: source.clone(),
                            kind,
                            program: program.filter(|_| kind != DeploymentKind::Scheduled),
                            args: resource.args.clone(),
                            development,
                            prepares,
                            starts: None,
                        });
                    }
                    Known::Store(kind, engine) if !development => stores.push(StoreTrace {
                        key: key.clone(),
                        kind,
                        engine: engine.to_owned(),
                        source: StoreSource::Infra {
                            path: file.clone(),
                            line: resource.line,
                            name: name.clone(),
                            within: within.to_owned(),
                        },
                    }),
                    Known::Outside(label) if !development => outside.push(Found {
                        kind: OutsideKind::Infra,
                        value: label.to_owned(),
                        package: None,
                        at: source.clone(),
                        label: Some(label),
                        code: true,
                    }),
                    Known::Store(..) | Known::Outside(_) => {}
                }
            }
        }
    }
    // A schedule runs the program of the job it names, of the jobs its
    // folder declares.
    let jobs: Vec<(String, String, Deployment)> = (declared.iter())
        .filter(|job| job.kind == DeploymentKind::Job)
        .filter_map(|job| {
            let (file, resource) = job.key.split_once('#')?;
            Some((folder(file).to_owned(), resource.to_owned(), job.clone()))
        })
        .collect();
    for schedule in &mut declared {
        let Some((at, body)) = schedules.get(&schedule.key) else {
            continue;
        };
        let started = jobs.iter().find(|(folder, resource, _)| {
            let named = body.match_indices(resource.as_str()).any(|(from, _)| {
                let after = body[from + resource.len()..].chars().next();
                !after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            folder == at && named
        });
        if let Some((_, _, job)) = started {
            schedule.starts = Some(job.key.clone());
            schedule.program.clone_from(&job.program);
        }
    }
    deployments.extend(declared);
}
