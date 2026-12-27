//! The inference engines that translate: programs the human runs models
//! with already, as llama.cpp, MLX, Ollama and LM Studio, or one of
//! their own, each of which speaks `OpenAI`'s chat completions API (see
//! [`super::server`]). Cox keeps no models: it finds what is on this
//! machine of each engine, its programs and the models in its sight, and
//! the human chooses among them on the settings screen, which
//! `settings.json` keeps under `translation`, as
//!
//! ```json
//! "engine": "llama.cpp",
//! "engines": {
//!   "llama.cpp": { "model": "~/models/a.gguf", "args": ["-c", "16384"] },
//!   "Ollama": { "model": "translategemma:4b" },
//!   "vLLM": { "url": "http://host:8000/v1", "model": "pfnet/plamo-3-translate-8b" },
//!   "kobold": { "start": ["koboldcpp", "--port", "{port}", "--model", "{model}"],
//!               "models": "~/models" }
//! }
//! ```
//!
//! An entry named as an engine Cox knows ([`Kind`]) holds only what the
//! human chose of it. Any other is an engine of the human's own: a server
//! that runs already, by its `url`, or a command Cox starts when there is
//! something to translate, as `start`.
//!
//! One rule says what translates ([`resolve`]): of what was found
//! ([`look`]), the model and the program the human chose, or else the
//! first found, a model whose name tells that it translates before any
//! other. The translator and the settings screen both go by it, so the
//! screen shows what runs.
//!
//! What the screen changes of the translation it changes one key at a
//! time ([`change`]), leaving what else the file holds of it as it was.

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value};

use super::dialect::Dialect;
use super::server::{WEB, endpoint};
use crate::programs::agents::check;
use crate::programs::binaries::{self, Candidate, Choice, Managed, Prefers, Runs as Which, Source};
use crate::programs::tools::Around;
use crate::settings::{self, NoWords, PORT, Server, Start};

/// The environment variable that says where Hugging Face keeps what it
/// downloads, when it is not `~/.cache/huggingface`.
pub const HF_HOME: &str = "HF_HOME";

/// What stands for the model in the words of a start command.
pub const MODEL: &str = "{model}";

/// The key of `settings.json` the translation is kept as.
pub const TRANSLATION: &str = "translation";

/// What the server the settings name as `server`, as they did before
/// they named engines, is listed as among the engines.
const LEGACY: &str = "Server";

/// Why an engine that names a path from `~` is not read where there is
/// no home directory.
const NO_HOME: &str = "there is no home directory for the ~ of an engine to stand for";

/// How deep a folder of models is looked into.
const DEPTH: usize = 4;

/// How long a server has to say what it serves.
const SAYS_WITHIN: Duration = Duration::from_millis(1500);

/// An engine Cox knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    LlamaCpp,
    Mlx,
    Ollama,
    LmStudio,
}

/// What holds of an engine Cox knows.
struct Spec {
    /// What it is listed as, and its entry of `engines` named.
    name: &'static str,
    runs: Runs,
    /// Whether it is asked for a model by the model's id, and not only
    /// started with it.
    asked_by_model: bool,
}

/// How an engine Cox knows runs.
#[derive(Clone, Copy)]
enum Runs {
    /// Cox starts this program when there is something to translate, with
    /// these words after it, [`MODEL`] and [`PORT`] in them.
    OnDemand {
        program: &'static str,
        with: &'static [&'static str],
    },
    /// It runs already, at this address unless the settings say another,
    /// and says what it serves so.
    Already { url: &'static str, lists: Lists },
}

/// How a server says what it serves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lists {
    /// As Ollama does, at `/api/tags`, with its version at
    /// `/api/version`.
    Ollama,
    /// As `OpenAI`'s API does, at `/v1/models`.
    OpenAi,
}

impl Kind {
    /// Every engine Cox knows, in the order the settings screen lists
    /// them.
    pub const ALL: [Self; 4] = [Self::LlamaCpp, Self::Mlx, Self::Ollama, Self::LmStudio];

    const fn spec(self) -> Spec {
        match self {
            Self::LlamaCpp => Spec {
                name: "llama.cpp",
                runs: Runs::OnDemand {
                    program: "llama-server",
                    with: &[
                        "-m",
                        MODEL,
                        "--host",
                        "127.0.0.1",
                        "--port",
                        PORT,
                        "--jinja",
                    ],
                },
                asked_by_model: false,
            },
            Self::Mlx => Spec {
                name: "MLX",
                runs: Runs::OnDemand {
                    program: "mlx_lm.server",
                    with: &["--model", MODEL, "--host", "127.0.0.1", "--port", PORT],
                },
                asked_by_model: true,
            },
            Self::Ollama => Spec {
                name: "Ollama",
                runs: Runs::Already {
                    url: "http://127.0.0.1:11434",
                    lists: Lists::Ollama,
                },
                asked_by_model: true,
            },
            Self::LmStudio => Spec {
                name: "LM Studio",
                runs: Runs::Already {
                    url: "http://127.0.0.1:1234",
                    lists: Lists::OpenAi,
                },
                asked_by_model: true,
            },
        }
    }

    /// What it is listed as, which its entry of `engines` is named.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.spec().name
    }

    /// The engine Cox knows as `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The program Cox starts of it, when Cox starts it.
    #[must_use]
    pub const fn program(self) -> Option<&'static str> {
        match self.spec().runs {
            Runs::OnDemand { program, .. } => Some(program),
            Runs::Already { .. } => None,
        }
    }
}

/// An engine, as the settings say it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Engine {
    /// What it is listed as.
    pub name: String,
    pub how: How,
    /// The model the human chose of it: what it is asked for, or started
    /// with, a file's path already whole.
    pub model: Option<String>,
    /// How its model is asked, when the human says, and the model's name
    /// does not.
    pub dialect: Option<Dialect>,
}

/// How an engine runs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum How {
    /// A program of an engine Cox knows, which Cox starts on demand.
    Program {
        kind: Kind,
        /// The one the human chose of those found.
        binary: Option<PathBuf>,
        /// What the human has it started with, after Cox's own words.
        args: Vec<String>,
        /// How long it stays with nothing to translate.
        idle: Duration,
    },
    /// A server that runs already: of an engine Cox knows, or the
    /// human's own.
    Serving { kind: Option<Kind>, url: String },
    /// A command of the human's own, which Cox starts on demand.
    Command {
        /// The program and its arguments, [`PORT`] and [`MODEL`] in them.
        start: Vec<String>,
        /// Where it answers, [`PORT`] in it.
        url: String,
        /// The folder its models are looked for in.
        models: Option<PathBuf>,
        idle: Duration,
    },
}

impl How {
    /// How an engine the human added runs: started by `start`, or else
    /// answering at `url` already.
    fn added(
        start: Option<Vec<String>>,
        url: Option<String>,
        models: Option<PathBuf>,
        idle: Duration,
    ) -> Result<Self, &'static str> {
        match (start, url) {
            (Some(start), url) => Ok(Self::Command {
                start,
                url: url.unwrap_or_else(|| format!("http://127.0.0.1:{PORT}")),
                models,
                idle,
            }),
            (None, Some(url)) if url.contains(PORT) => {
                Err("an engine's \"url\" has a {port}, and no \"start\" to find one for")
            }
            (None, Some(url)) => Ok(Self::Serving { kind: None, url }),
            (None, None) => Err("an engine of \"engines\" has neither a \"url\" nor a \"start\""),
        }
    }
}

impl Engine {
    /// The engine called `name`, as `entry`, its entry of `engines`,
    /// says it, for a human whose home directory is `user`: one Cox knows
    /// needs no entry, and any other does.
    ///
    /// # Errors
    ///
    /// What is wrong with the entry, for the human to read.
    pub fn of(
        name: &str,
        entry: Option<&Value>,
        user: Option<&Path>,
    ) -> Result<Self, &'static str> {
        let empty = Value::Object(Map::new());
        let kind = Kind::named(name);
        let entry = match (entry, kind) {
            (Some(entry), _) if entry.is_object() => entry,
            (Some(_), _) => return Err("its entry of \"engines\" is not an object"),
            (None, Some(_)) => &empty,
            (None, None) => return Err("its \"engine\" is none of its \"engines\""),
        };
        let word = |key: &str, wrong: &'static str| match entry.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(word)) if !word.trim().is_empty() => Ok(Some(word.trim())),
            Some(_) => Err(wrong),
        };
        let path = |key: &str, wrong: &'static str| -> Result<Option<PathBuf>, &'static str> {
            let Some(word) = word(key, wrong)? else {
                return Ok(None);
            };
            let path = settings::expanded_word(word, user).ok_or(NO_HOME)?;
            let path = PathBuf::from(path);
            if path.is_absolute() {
                Ok(Some(path))
            } else {
                Err(wrong)
            }
        };
        let words = |key: &str, wrong: &'static str| {
            settings::words_of(entry.get(key), user).map_err(|no| match no {
                NoWords::NotWords => wrong,
                NoWords::NoHome => NO_HOME,
            })
        };
        let model = word("model", "an engine's \"model\" is not the name of a model")?
            .map(|model| settings::expanded_word(model, user).ok_or(NO_HOME))
            .transpose()?;
        let dialect = word(
            "dialect",
            "an engine's \"dialect\" is not \"chat\" or \"plamo\"",
        )?
        .map(|dialect| {
            Dialect::named(dialect).ok_or("an engine's \"dialect\" is not \"chat\" or \"plamo\"")
        })
        .transpose()?;
        let idle = settings::idle_of(entry.get("idle"))
            .ok_or("an engine's \"idle\" is not a number of seconds")?;
        let url = settings::url_of(entry.get("url"))
            .map_err(|()| "an engine's \"url\" is not an address from http:// or https://")?;
        let how = match kind.map(|kind| (kind, kind.spec().runs)) {
            Some((kind, Runs::OnDemand { .. })) => How::Program {
                kind,
                binary: path(
                    "binary",
                    "an engine's \"binary\" is not a path from / or ~/",
                )?,
                args: words("args", "an engine's \"args\" is not a list of words")?
                    .unwrap_or_default(),
                idle,
            },
            Some((kind, Runs::Already { url: default, .. })) => {
                let url = url.unwrap_or_else(|| default.to_owned());
                if url.contains(PORT) {
                    return Err(
                        "an engine's \"url\" has a {port}, and no \"start\" to find one for",
                    );
                }
                How::Serving {
                    kind: Some(kind),
                    url,
                }
            }
            None => {
                let wrong = "an engine's \"start\" is not a list of words";
                let start = words("start", wrong)?;
                if start.as_ref().is_some_and(Vec::is_empty) {
                    return Err(wrong);
                }
                let models = path(
                    "models",
                    "an engine's \"models\" is not a folder from / or ~/",
                )?;
                How::added(start, url, models, idle)?
            }
        };
        Ok(Self {
            name: name.to_owned(),
            how,
            model,
            dialect,
        })
    }

    /// `server`, what the settings name as `server`, as the engine it is
    /// listed as, called `name`.
    fn of_server(name: &str, server: &Server) -> Self {
        let how = match &server.start {
            Some(start) => How::Command {
                start: start.command.clone(),
                url: server.url.clone(),
                models: None,
                idle: start.idle,
            },
            None => How::Serving {
                kind: None,
                url: server.url.clone(),
            },
        };
        Self {
            name: name.to_owned(),
            how,
            model: server.model.clone(),
            dialect: Some(server.dialect),
        }
    }

    /// The engine Cox knows that this is, unless it is the human's own.
    #[must_use]
    pub const fn kind(&self) -> Option<Kind> {
        match &self.how {
            How::Program { kind, .. } => Some(*kind),
            How::Serving { kind, .. } => *kind,
            How::Command { .. } => None,
        }
    }

    /// Where it answers, when it runs already.
    #[must_use]
    pub fn serves_at(&self) -> Option<&str> {
        match &self.how {
            How::Serving { url, .. } => Some(url),
            How::Program { .. } | How::Command { .. } => None,
        }
    }

    /// The program Cox starts of it, by its name, when Cox starts it.
    #[must_use]
    pub fn program(&self) -> Option<&str> {
        match &self.how {
            How::Program { kind, .. } => kind.program(),
            How::Command { start, .. } => start.first().map(String::as_str),
            How::Serving { .. } => None,
        }
    }

    /// Whether what starts it is given a model: an engine Cox knows is,
    /// and a command of the human's own where it says [`MODEL`].
    fn starts_with_model(&self) -> bool {
        match &self.how {
            How::Program { .. } => true,
            How::Command { start, .. } => start.iter().any(|word| word.contains(MODEL)),
            How::Serving { .. } => false,
        }
    }
}

/// Where a model was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// `~/models`.
    Models,
    /// What llama.cpp downloaded.
    LlamaCache,
    /// What Hugging Face's tools downloaded.
    HuggingFace,
    /// What LM Studio downloaded.
    LmStudio,
    /// What Ollama says it has.
    Ollama,
    /// What a server says it serves.
    Served,
    /// The folder the human named for an engine of their own.
    Folder,
}

impl fmt::Display for From {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Models => "~/models",
            Self::LlamaCache => "llama.cpp cache",
            Self::HuggingFace => "Hugging Face",
            Self::LmStudio => "LM Studio",
            Self::Ollama => "ollama list",
            Self::Served => "/v1/models",
            Self::Folder => "folder",
        })
    }
}

/// A model in an engine's sight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// What the engine is asked for, or started with: a file's path, or
    /// an id as `org/name`.
    pub id: String,
    /// Where it is on this machine, when it is.
    pub path: Option<PathBuf>,
    /// How many bytes it takes, when that is known.
    pub size: Option<u64>,
    pub from: From,
}

impl Model {
    /// What it is called: its file's name where its id is a path, or
    /// else its id.
    #[must_use]
    pub fn title(&self) -> &str {
        match &self.path {
            Some(path) if Path::new(&self.id) == path => path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(&self.id),
            _ => &self.id,
        }
    }
}

/// What was found of an engine on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The programs that start it, where Cox starts it.
    pub binaries: Vec<Candidate>,
    /// The models in its sight.
    pub models: Vec<Model>,
    /// For one that runs already, its version once it answered, where it
    /// says one, or why it does not answer.
    pub served: Option<Result<Option<String>, String>>,
}

/// What a server that runs already says of itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Served {
    pub models: Vec<Model>,
    pub version: Option<String>,
}

/// Whether the file called `name` is a part of a model split in
/// several, past the first, which is the one llama.cpp is given: as
/// `x-00002-of-00003.gguf`.
fn is_later_part(name: &str) -> bool {
    let Some((before, of)) = name.rsplit_once("-of-") else {
        return false;
    };
    let digits = |word: &str| word.len() == 5 && word.bytes().all(|byte| byte.is_ascii_digit());
    let part = before.rsplit_once('-').map(|(_, part)| part);
    let of = of.split('.').next().unwrap_or_default();
    part.is_some_and(|part| digits(part) && digits(of) && part != "00001")
}

/// Whether `file` is a model as llama.cpp reads one, and not the
/// projector that goes with one, nor a later part of one.
fn is_gguf(file: &Path) -> bool {
    let named = file.file_name().and_then(|name| name.to_str());
    let named = named
        .is_some_and(|name| !name.to_lowercase().starts_with("mmproj") && !is_later_part(name));
    let gguf = file
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("gguf"));
    named && gguf && file.is_file()
}

/// What `folder` holds, by name.
fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    entries
}

/// The models llama.cpp reads in `folder`, as deep as `depth` folders
/// down, by name.
fn ggufs(folder: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in entries(folder) {
        if is_gguf(&entry) {
            found.push(entry);
        } else if depth > 0 && entry.is_dir() {
            found.extend(ggufs(&entry, depth - 1));
        }
    }
    found
}

/// How many bytes `file` takes.
fn size(file: &Path) -> Option<u64> {
    fs::metadata(file).ok().map(|metadata| metadata.len())
}

/// The model the file at `path` is, found in `from`.
fn file(path: PathBuf, from: From) -> Model {
    Model {
        id: path.to_string_lossy().into_owned(),
        size: size(&path),
        path: Some(path),
        from,
    }
}

/// The folder Hugging Face's tools keep the repositories they downloaded
/// in, as `around` says.
fn hub(around: &Around) -> Option<PathBuf> {
    let home = around.variable(HF_HOME).map(PathBuf::from);
    let home = home.or_else(|| Some(around.home.as_ref()?.join(".cache/huggingface")));
    Some(home?.join("hub"))
}

/// The repositories of models Hugging Face's tools downloaded, each by
/// its id, as `org/name`, with its snapshots, by name.
fn repositories(around: &Around) -> Vec<(String, Vec<PathBuf>)> {
    let Some(hub) = hub(around) else {
        return Vec::new();
    };
    entries(&hub)
        .into_iter()
        .filter_map(|repository| {
            let name = repository.file_name()?.to_str()?;
            let id = name.strip_prefix("models--")?.replacen("--", "/", 1);
            Some((id, entries(&repository.join("snapshots"))))
        })
        .collect()
}

/// The models llama.cpp reads on this machine, as `around` says it.
fn llama_models(around: &Around) -> Vec<Model> {
    let Some(home) = &around.home else {
        return Vec::new();
    };
    let within = |folder: &str, from| {
        let found = ggufs(&home.join(folder), DEPTH);
        found.into_iter().map(move |path| file(path, from))
    };
    let mut models: Vec<Model> = within("models", From::Models)
        .chain(within("Library/Caches/llama.cpp", From::LlamaCache))
        .chain(within(".cache/llama.cpp", From::LlamaCache))
        .collect();
    for (_, snapshots) in repositories(around) {
        let found = snapshots.iter().flat_map(|snapshot| ggufs(snapshot, DEPTH));
        models.extend(found.map(|path| file(path, From::HuggingFace)));
    }
    models.extend(within(".lmstudio/models", From::LmStudio));
    // A file two folders lead to, as by a link, is one model.
    let mut seen = HashSet::new();
    models.retain(|model| {
        let path = model
            .path
            .as_ref()
            .and_then(|path| path.canonicalize().ok());
        path.is_none_or(|path| seen.insert(path))
    });
    models
}

/// The models MLX reads on this machine: the repositories Hugging Face's
/// tools downloaded whose snapshot holds weights as MLX takes them.
fn mlx_models(around: &Around) -> Vec<Model> {
    let is_mlx = |snapshot: &PathBuf| {
        let held = entries(snapshot);
        let weights = |extension: &str| {
            held.iter()
                .any(|file| file.extension().is_some_and(|has| has == extension))
        };
        snapshot.join("config.json").is_file() && weights("safetensors") && !weights("gguf")
    };
    repositories(around)
        .into_iter()
        .filter_map(|(id, snapshots)| {
            let snapshot = snapshots.into_iter().rev().find(is_mlx)?;
            let weights = entries(&snapshot).into_iter().filter(|file| {
                file.extension()
                    .is_some_and(|extension| extension == "safetensors")
            });
            Some(Model {
                id,
                size: Some(weights.filter_map(|file| size(&file)).sum()),
                path: Some(snapshot),
                from: From::HuggingFace,
            })
        })
        .collect()
}

/// The models LM Studio downloaded, each by its id, as `publisher/repo`,
/// with the first of its files: what it serves once its app is open.
fn lm_studio_models(around: &Around) -> Vec<Model> {
    let Some(home) = &around.home else {
        return Vec::new();
    };
    let mut models = Vec::new();
    for publisher in entries(&home.join(".lmstudio/models")) {
        for repository in entries(&publisher) {
            let Some(path) = ggufs(&repository, 0).into_iter().next() else {
                continue;
            };
            let name = |folder: &Path| {
                let name = folder.file_name().map(|name| name.to_string_lossy());
                name.unwrap_or_default().into_owned()
            };
            models.push(Model {
                id: format!("{}/{}", name(&publisher), name(&repository)),
                size: size(&path),
                path: Some(path),
                from: From::LmStudio,
            });
        }
    }
    models
}

/// The models of `engine` that are files of this machine, as `around`
/// says it: those the engine reads without being asked, where Cox knows
/// where it keeps them.
#[must_use]
pub fn local_models(engine: &Engine, around: &Around) -> Vec<Model> {
    match &engine.how {
        How::Program {
            kind: Kind::LlamaCpp,
            ..
        } => llama_models(around),
        How::Program { .. } => mlx_models(around),
        How::Serving {
            kind: Some(Kind::LmStudio),
            ..
        } => lm_studio_models(around),
        How::Serving { .. } => Vec::new(),
        How::Command { models, .. } => models
            .iter()
            .flat_map(|folder| ggufs(folder, DEPTH))
            .map(|path| file(path, From::Folder))
            .collect(),
    }
}

/// The programs that start `engine` on this machine, as `around` says
/// it, in the order they are looked for: on the `PATH`, then where
/// Homebrew and the human's own installs put programs. A program the
/// human chose that is found nowhere is among them too.
#[must_use]
pub fn binaries(engine: &Engine, around: &Around) -> Vec<Candidate> {
    let candidate = |source: fn(&Path) -> Source| {
        move |path: PathBuf| Candidate {
            source: source(&path),
            path,
            version: None,
        }
    };
    match &engine.how {
        How::Serving { .. } => Vec::new(),
        How::Command { start, .. } => {
            let path = around.path.clone().unwrap_or_default();
            let program = start.first().map_or("", String::as_str);
            binaries::programs(program, &path, Path::new("/"))
                .into_iter()
                .map(candidate(Source::of))
                .collect()
        }
        How::Program { kind, binary, .. } => {
            let program = kind.program().unwrap_or_default();
            let folders = around.searched();
            let files = folders.into_iter().map(|folder| folder.join(program));
            let mut found: Vec<Candidate> = binaries::each_once(files)
                .into_iter()
                .map(candidate(Source::of))
                .collect();
            if let Some(chosen) = binary
                && found.iter().all(|found| found.path != *chosen)
                && check::runs(chosen)
            {
                found.push(candidate(|_| Source::Other("Chosen"))(chosen.clone()));
            }
            found
        }
    }
}

/// What the server at `url` says of itself: of `kind`, or one that
/// speaks `OpenAI`'s API alone. It asks the server, so it is not for
/// where the window draws.
///
/// # Errors
///
/// Why the server does not answer.
pub fn served(kind: Option<Kind>, url: &str) -> Result<Served, String> {
    let lists = match kind.map(|kind| kind.spec().runs) {
        Some(Runs::Already { lists, .. }) => lists,
        Some(Runs::OnDemand { .. }) | None => Lists::OpenAi,
    };
    let get = |url: &str| -> Result<Value, String> {
        let answer = WEB
            .get(url)
            .config()
            .timeout_global(Some(SAYS_WITHIN))
            .build()
            .call()
            .map_err(|error| error.to_string())?;
        if !answer.status().is_success() {
            return Err(format!("it answered {}", answer.status()));
        }
        let body = answer.into_body().read_to_string();
        let body = body.map_err(|error| error.to_string())?;
        serde_json::from_str(&body).map_err(|_| "it answered what is not JSON".to_owned())
    };
    let listed = |answer: &Value, key: &str| -> Vec<Value> {
        let listed = answer.get(key).and_then(Value::as_array);
        listed.cloned().unwrap_or_default()
    };
    match lists {
        Lists::Ollama => {
            let base = url.trim_end_matches('/').trim_end_matches("/v1");
            let tags = get(&format!("{base}/api/tags"))?;
            let listed = listed(&tags, "models");
            let models = listed.iter().filter_map(|model| {
                Some(Model {
                    id: model.get("name")?.as_str()?.to_owned(),
                    path: None,
                    size: model.get("size").and_then(Value::as_u64),
                    from: From::Ollama,
                })
            });
            let version = get(&format!("{base}/api/version")).ok();
            let version = version
                .as_ref()
                .and_then(|version| version.get("version")?.as_str())
                .map(str::to_owned);
            Ok(Served {
                models: models.collect(),
                version,
            })
        }
        Lists::OpenAi => {
            let answer = get(&endpoint(url, "models"))?;
            let listed = listed(&answer, "data");
            let models = listed.iter().filter_map(|model| {
                Some(Model {
                    id: model.get("id")?.as_str()?.to_owned(),
                    path: None,
                    size: None,
                    from: From::Served,
                })
            });
            Ok(Served {
                models: models.collect(),
                version: None,
            })
        }
    }
}

/// What is found of `engine` on this machine, as `around` says it: its
/// programs and its models, and, of one that runs already, what it says
/// it serves, or else what Cox finds of its files. It asks the server,
/// so it is not for where the window draws.
#[must_use]
pub fn look(engine: &Engine, around: &Around) -> Found {
    let local = local_models(engine, around);
    let Some(url) = engine.serves_at() else {
        return Found {
            binaries: binaries(engine, around),
            models: local,
            served: None,
        };
    };
    match served(engine.kind(), url) {
        Ok(served) => Found {
            binaries: Vec::new(),
            models: served.models,
            served: Some(Ok(served.version)),
        },
        Err(why) => Found {
            binaries: Vec::new(),
            models: local,
            served: Some(Err(why)),
        },
    }
}

/// Which model an engine is asked for, or started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// The one found, by where it is among those found.
    Found(usize),
    /// The one the human wrote, which is none of those found.
    Written(String),
}

/// The model of `engine` in use, of `models`, those found: the one the
/// human chose, found or not, or else the first whose name tells that
/// it translates, or else the first.
#[must_use]
pub fn model_in_use(engine: &Engine, models: &[Model]) -> Option<Pick> {
    if let Some(chosen) = &engine.model {
        let found = models.iter().position(|model| model.id == *chosen);
        return Some(found.map_or_else(|| Pick::Written(chosen.clone()), Pick::Found));
    }
    let translates = |model: &Model| Dialect::told_by(&model.id) != Dialect::Chat;
    let first = (!models.is_empty()).then_some(0);
    models
        .iter()
        .position(translates)
        .or(first)
        .map(Pick::Found)
}

/// The program of `binaries`, those found, that starts `engine`: the one
/// the human chose, while it is there, or else the first.
#[must_use]
pub fn binary_in_use(engine: &Engine, binaries: &[Candidate]) -> Option<usize> {
    let choice = match &engine.how {
        How::Program {
            binary: Some(binary),
            ..
        } => Some(Choice::At(binary.clone())),
        _ => None,
    };
    match binaries::resolve(binaries, &Managed::None, choice.as_ref(), Prefers::Path) {
        Which::At(at) => Some(at),
        Which::Managed | Which::Nothing => None,
    }
}

/// How the model `model` of `engine` is asked: as the settings say, or
/// else as its name tells.
#[must_use]
pub fn dialect_in_use(engine: &Engine, model: Option<&str>) -> Dialect {
    let told = || Dialect::told_by(model.unwrap_or_default());
    engine.dialect.unwrap_or_else(told)
}

/// Why an engine translates nothing as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrong {
    /// No program that starts it is on this machine.
    NoBinary,
    /// It has no model to translate with.
    NoModels,
    /// It does not answer, for this reason, and so says no model.
    NotRunning(String),
}

impl Wrong {
    /// Why `engine` translates nothing, as the translator says it.
    #[must_use]
    pub fn said_of(&self, engine: &Engine) -> String {
        let name = &engine.name;
        match self {
            Self::NoBinary => {
                let program = engine.program().unwrap_or("program");
                format!("{name} has no {program} on this machine to start")
            }
            Self::NoModels => format!("{name} has no model to translate with"),
            Self::NotRunning(why) => {
                let url = engine.serves_at().unwrap_or_default();
                format!("{name} does not answer at {url}: {why}")
            }
        }
    }
}

/// What translates as `engine`, of `found`, what was found of it: the
/// server to ask, with what starts it, the model it is asked for and how.
///
/// # Errors
///
/// Why it translates nothing as it stands.
pub fn resolve(engine: &Engine, found: &Found) -> Result<Server, Wrong> {
    let model = model_in_use(engine, &found.models).map(|pick| match pick {
        Pick::Found(at) => found.models[at].id.clone(),
        Pick::Written(model) => model,
    });
    let dialect = dialect_in_use(engine, model.as_deref());
    let with_model = |words: &[String], model: Option<&String>| -> Vec<String> {
        let model = model.map_or("", String::as_str);
        words
            .iter()
            .map(|word| word.replace(MODEL, model))
            .collect()
    };
    match &engine.how {
        How::Program {
            kind, args, idle, ..
        } => {
            let binary = binary_in_use(engine, &found.binaries).ok_or(Wrong::NoBinary)?;
            let model = model.ok_or(Wrong::NoModels)?;
            let spec = kind.spec();
            let Runs::OnDemand { with, .. } = spec.runs else {
                return Err(Wrong::NoBinary);
            };
            let binary = found.binaries[binary].path.to_string_lossy().into_owned();
            let words = with.iter().chain(dialect.starts(*kind));
            let words: Vec<String> = words.map(|word| (*word).to_owned()).collect();
            let mut command = vec![binary];
            command.extend(with_model(&words, Some(&model)));
            command.extend(args.iter().cloned());
            Ok(Server {
                url: format!("http://127.0.0.1:{PORT}"),
                start: Some(Start {
                    command,
                    idle: *idle,
                }),
                model: spec.asked_by_model.then_some(model),
                dialect,
            })
        }
        How::Serving { kind, url } => {
            let unsaid = match &found.served {
                Some(Err(why)) => Wrong::NotRunning(why.clone()),
                _ => Wrong::NoModels,
            };
            // A server of the human's own that answers and lists no
            // model may need none named.
            let needs = kind.is_some() || matches!(found.served, Some(Err(_)));
            if model.is_none() && needs {
                return Err(unsaid);
            }
            Ok(Server {
                url: url.clone(),
                start: None,
                model,
                dialect,
            })
        }
        How::Command {
            start, url, idle, ..
        } => {
            if model.is_none() && engine.starts_with_model() {
                return Err(Wrong::NoModels);
            }
            Ok(Server {
                url: url.clone(),
                start: Some(Start {
                    command: with_model(start, model.as_ref()),
                    idle: *idle,
                }),
                model,
                dialect,
            })
        }
    }
}

/// What translates as `engine` on this machine now (see [`look`] and
/// [`resolve`]). It reads folders and may ask a server, so it is for the
/// translator's thread.
///
/// # Errors
///
/// Why it translates nothing as it stands, for the human to read.
pub fn resolve_here(engine: &Engine) -> Result<Server, String> {
    let found = look(engine, &Around::here());
    resolve(engine, &found).map_err(|wrong| wrong.said_of(engine))
}

/// How an engine stands, as the settings screen says it in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It runs already, and answers.
    Running,
    /// Cox starts it when there is something to translate.
    OnDemand,
    /// It is to run already, and does not answer.
    NotRunning,
    /// No program that starts it is on this machine.
    NotFound,
    /// It has no model to translate with.
    NoModels,
}

impl State {
    /// How `engine` stands, of `found`, what was found of it.
    #[must_use]
    pub fn of(engine: &Engine, found: &Found) -> Self {
        let not_running = matches!(found.served, Some(Err(_)));
        match resolve(engine, found) {
            Err(Wrong::NotRunning(_)) => Self::NotRunning,
            _ if not_running => Self::NotRunning,
            Err(Wrong::NoBinary) => Self::NotFound,
            Err(Wrong::NoModels) => Self::NoModels,
            Ok(server) if server.start.is_none() => Self::Running,
            // A command of the human's own names its program itself.
            Ok(_) if found.binaries.is_empty() => Self::NotFound,
            Ok(_) => Self::OnDemand,
        }
    }

    /// The word the settings screen says it in.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::OnDemand => "On demand",
            Self::NotRunning => "Not running",
            Self::NotFound => "Not found",
            Self::NoModels => "No models",
        }
    }

    /// Whether the engine translates as it stands.
    #[must_use]
    pub const fn ready(self) -> bool {
        matches!(self, Self::Running | Self::OnDemand)
    }
}

/// What translates, as the settings name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uses {
    /// The agent a new chat talks to.
    Default,
    /// The agent of this name.
    Agent(String),
    /// The engine listed by this name.
    Engine(String),
}

/// Where an engine of the list is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// One Cox knows, listed whether the settings say anything of it.
    Known(Kind),
    /// One the human added to `engines`.
    Added,
    /// The server the settings name as `server`, as they did before
    /// they named engines.
    Server,
}

/// An engine as the settings screen lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub origin: Origin,
    /// The engine, or what is wrong with what the settings say of it.
    pub engine: Result<Engine, &'static str>,
}

/// The translation as `settings.json` holds it, for the settings screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The language, or nothing while the human named none.
    pub language: String,
    /// Whether the human turned translating off.
    pub off: bool,
    pub uses: Uses,
    /// The engines Cox knows, then the human's own, then the server the
    /// settings name as `server`, if they do.
    pub engines: Vec<Entry>,
}

impl Listed {
    /// What `kept`, the settings' `translation`, says, for a human whose
    /// home directory is `user`.
    #[must_use]
    pub fn of(kept: Option<&Value>, user: Option<&Path>) -> Self {
        let empty = Map::new();
        let kept = kept.and_then(Value::as_object).unwrap_or(&empty);
        let word = |key: &str| {
            let word = kept.get(key).and_then(Value::as_str).map(str::trim);
            word.filter(|word| !word.is_empty()).map(str::to_owned)
        };
        let entries = kept.get("engines").and_then(Value::as_object);
        let entry = |name: &str| entries.and_then(|entries| entries.get(name));
        let mut engines: Vec<Entry> = Kind::ALL
            .into_iter()
            .map(|kind| Entry {
                name: kind.name().to_owned(),
                origin: Origin::Known(kind),
                engine: Engine::of(kind.name(), entry(kind.name()), user),
            })
            .collect();
        let added = entries.into_iter().flatten();
        let added = added.filter(|(name, _)| Kind::named(name).is_none());
        engines.extend(added.map(|(name, entry)| Entry {
            name: name.clone(),
            origin: Origin::Added,
            engine: Engine::of(name, Some(entry), user),
        }));
        let server = kept.get("server").filter(|server| !server.is_null());
        let legacy = server.map(|server| {
            let name = legacy_name(kept);
            let engine = Server::of(server, user).map(|server| Engine::of_server(&name, &server));
            Entry {
                name,
                origin: Origin::Server,
                engine,
            }
        });
        let chosen = match (word("engine"), word("agent"), &legacy) {
            (Some(engine), _, _) => Uses::Engine(engine),
            (None, Some(agent), _) => Uses::Agent(agent),
            (None, None, Some(legacy)) => Uses::Engine(legacy.name.clone()),
            (None, None, None) => Uses::Default,
        };
        engines.extend(legacy);
        Self {
            language: word("language").unwrap_or_default(),
            off: kept.get("off") == Some(&Value::Bool(true)),
            uses: chosen,
            engines,
        }
    }

    /// The translation as this Cox's `settings.json` holds it now.
    #[must_use]
    pub fn here() -> Self {
        Self::of(
            settings::kept(TRANSLATION).as_ref(),
            crate::host::home::home().as_deref(),
        )
    }
}

/// What the server `translation` names as `server` is listed as: a name
/// none of its `engines` has.
fn legacy_name(translation: &Map<String, Value>) -> String {
    let engines = translation.get("engines").and_then(Value::as_object);
    let taken = |name: &str| engines.is_some_and(|engines| engines.contains_key(name));
    let mut name = LEGACY.to_owned();
    let mut count = 1;
    while taken(&name) {
        count += 1;
        name = format!("{LEGACY} {count}");
    }
    name
}

/// A key of an engine's entry that the settings screen changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Model,
    Binary,
    Args,
    Url,
    Start,
    Models,
    Idle,
    Dialect,
}

impl Key {
    /// The key, as `settings.json` has it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Binary => "binary",
            Self::Args => "args",
            Self::Url => "url",
            Self::Start => "start",
            Self::Models => "models",
            Self::Idle => "idle",
            Self::Dialect => "dialect",
        }
    }
}

/// How an engine of the human's own runs, as they add it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adds {
    /// A server that runs already, at this address.
    Url(String),
    /// A command Cox starts on demand, with the folder its models are
    /// looked for in, if the human names one.
    Command {
        start: Vec<String>,
        models: Option<String>,
    },
}

/// A change of the translation, as the settings screen makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Names the language; emptied, names none, which turns translating
    /// off and keeps the rest.
    Language(String),
    /// Turns translating off, or on again.
    Off(bool),
    /// Has this translate from now on, which turns translating on.
    Use(Uses),
    /// Adds an engine of the human's own, called `name`.
    Add { name: String, how: Adds },
    /// Keeps `value` as `key` of the engine called `engine`, or takes
    /// the key out with none.
    Set {
        engine: String,
        key: Key,
        value: Option<Value>,
    },
    /// Takes the engine of this name out of the settings.
    Remove(String),
}

/// Why the translation stays as it was, for the human to read.
#[derive(Debug)]
pub enum Unchanged {
    /// It would be one Cox cannot read, for this reason.
    Wrong(&'static str),
    /// It names no language yet.
    NoLanguage,
    /// The engine to add has no name.
    Unnamed,
    /// An engine has the name of the one to add already.
    Listed,
    /// No engine of the name is listed, as when another program took it
    /// out meanwhile.
    Unlisted,
    /// The file cannot be read as settings, or written.
    NotKept(anyhow::Error),
}

impl fmt::Display for Unchanged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wrong(why) => write!(f, "Cox cannot translate so: {why}."),
            Self::NoLanguage => f.write_str("Name the language first."),
            Self::Unnamed => f.write_str("Name the engine."),
            Self::Listed => f.write_str("An engine has that name already."),
            Self::Unlisted => f.write_str("settings.json lists no engine of that name now."),
            Self::NotKept(error) => write!(f, "Cox cannot keep it: {error:#}"),
        }
    }
}

/// Changes the translation of this Cox's `settings.json` as `change`
/// says, leaving what else the file holds of it as it was.
///
/// # Errors
///
/// Why it is not changed, which leaves the file as it was.
pub fn change(change: Change) -> Result<(), Unchanged> {
    let kept = settings::kept(TRANSLATION);
    let changed = changed(kept, change, crate::host::home::home().as_deref())?;
    settings::keep(TRANSLATION, changed).map_err(Unchanged::NotKept)
}

/// Moves the server `translation` names as `server` among its `engines`,
/// under the name it is listed by, where the settings can say more of it
/// than `server` can, and answers that name.
fn moved(translation: &mut Map<String, Value>) -> Option<String> {
    let name = legacy_name(translation);
    let Value::Object(mut server) = translation.remove("server")? else {
        return None;
    };
    if let Some(style) = server.remove("style") {
        server.insert(Key::Dialect.key().to_owned(), style);
    }
    let engines = translation
        .entry("engines")
        .or_insert_with(|| Value::Object(Map::new()));
    engines
        .as_object_mut()?
        .insert(name.clone(), Value::Object(server));
    Some(name)
}

/// The `engines` of `translation`, to change.
fn engines_of(translation: &mut Map<String, Value>) -> Result<&mut Map<String, Value>, Unchanged> {
    let engines = translation
        .entry("engines")
        .or_insert_with(|| Value::Object(Map::new()));
    engines
        .as_object_mut()
        .ok_or(Unchanged::Wrong("its \"engines\" is not an object"))
}

/// Has `translation` translate by `chosen`, of which `legacy` is the
/// name the server of before is listed by.
fn used(
    translation: &mut Map<String, Value>,
    chosen: Uses,
    legacy: Option<&str>,
) -> Result<(), Unchanged> {
    let named = translation.get("language").and_then(Value::as_str);
    if named.is_none_or(|language| language.trim().is_empty()) {
        return Err(Unchanged::NoLanguage);
    }
    translation.remove("off");
    translation.remove("agent");
    translation.remove("engine");
    match chosen {
        // The server is in use while the settings name neither.
        Uses::Engine(name) if legacy == Some(name.as_str()) => {}
        Uses::Engine(name) => {
            let listed =
                Kind::named(&name).is_some() || engines_of(translation)?.contains_key(&name);
            if !listed {
                return Err(Unchanged::Unlisted);
            }
            translation.insert("engine".to_owned(), name.into());
        }
        // An agent and a server are not named together.
        Uses::Agent(agent) => {
            moved(translation);
            translation.insert("agent".to_owned(), agent.into());
        }
        Uses::Default => {
            moved(translation);
        }
    }
    Ok(())
}

/// Adds to `translation` the engine `name`, which runs as `how` says.
fn added(
    translation: &mut Map<String, Value>,
    name: &str,
    how: Adds,
    legacy: Option<&str>,
    home: Option<&Path>,
) -> Result<(), Unchanged> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Unchanged::Unnamed);
    }
    let engines = engines_of(translation)?;
    if Kind::named(name).is_some() || engines.contains_key(name) || legacy == Some(name) {
        return Err(Unchanged::Listed);
    }
    let mut entry = Map::new();
    match how {
        Adds::Url(url) => {
            entry.insert(Key::Url.key().to_owned(), url.trim().into());
        }
        Adds::Command { start, models } => {
            entry.insert(Key::Start.key().to_owned(), start.into());
            let models = models.as_deref().map(str::trim);
            if let Some(models) = models.filter(|models| !models.is_empty()) {
                entry.insert(Key::Models.key().to_owned(), models.into());
            }
        }
    }
    let entry = Value::Object(entry);
    Engine::of(name, Some(&entry), home).map_err(Unchanged::Wrong)?;
    engines.insert(name.to_owned(), entry);
    Ok(())
}

/// Keeps `value` as `key` of the engine `engine` of `translation`, or
/// takes the key from it with no `value`.
fn set(
    translation: &mut Map<String, Value>,
    engine: &str,
    key: Key,
    value: Option<Value>,
    home: Option<&Path>,
) -> Result<(), Unchanged> {
    let known = Kind::named(engine).is_some();
    let engines = engines_of(translation)?;
    if !known && !engines.contains_key(engine) {
        return Err(Unchanged::Unlisted);
    }
    let entry = engines
        .entry(engine.to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    let keys = entry.as_object_mut().ok_or(Unchanged::Wrong(
        "its entry of \"engines\" is not an object",
    ))?;
    match value {
        Some(value) => {
            keys.insert(key.key().to_owned(), value);
        }
        None => {
            keys.remove(key.key());
        }
    }
    let emptied = keys.is_empty();
    Engine::of(engine, Some(entry), home).map_err(Unchanged::Wrong)?;
    // One Cox knows is listed whether it has an entry or not.
    if known && emptied {
        engines.remove(engine);
    }
    Ok(())
}

/// `kept`, the settings' `translation`, as `change` leaves it, for a
/// human whose home directory is `home`: nothing once it holds nothing.
fn changed(
    kept: Option<Value>,
    change: Change,
    home: Option<&Path>,
) -> Result<Option<Value>, Unchanged> {
    let mut translation = match kept {
        Some(Value::Object(kept)) => kept,
        _ => Map::new(),
    };
    // What Cox translated with before it asked a server, and no longer
    // reads.
    translation.remove("command");
    let in_use = Listed::of(Some(&Value::Object(translation.clone())), home).uses;
    let legacy = translation
        .get("server")
        .is_some_and(|server| !server.is_null())
        .then(|| legacy_name(&translation));
    match change {
        Change::Language(language) => {
            let language = language.trim();
            if language.is_empty() {
                translation.remove("language");
            } else {
                translation.insert("language".to_owned(), language.into());
            }
        }
        Change::Off(true) => {
            translation.insert("off".to_owned(), true.into());
        }
        Change::Off(false) => {
            translation.remove("off");
        }
        Change::Use(chosen) => used(&mut translation, chosen, legacy.as_deref())?,
        Change::Add { name, how } => {
            added(&mut translation, &name, how, legacy.as_deref(), home)?;
        }
        Change::Set { engine, key, value } => {
            // The server of before becomes an engine as it is changed,
            // and stays the one in use if it was.
            if legacy.as_ref() == Some(&engine) {
                moved(&mut translation);
                if in_use == Uses::Engine(engine.clone()) {
                    translation.insert("engine".to_owned(), engine.clone().into());
                }
            }
            set(&mut translation, &engine, key, value, home)?;
        }
        Change::Remove(name) => {
            if legacy.as_ref() == Some(&name) {
                translation.remove("server");
            } else if engines_of(&mut translation)?.remove(&name).is_none() {
                return Err(Unchanged::Unlisted);
            }
            if translation.get("engine").and_then(Value::as_str) == Some(name.as_str()) {
                translation.remove("engine");
            }
        }
    }
    let no_engines = translation
        .get("engines")
        .and_then(Value::as_object)
        .is_some_and(Map::is_empty);
    if no_engines {
        translation.remove("engines");
    }
    if translation.is_empty() {
        return Ok(None);
    }
    let translation = Value::Object(translation);
    settings::Translation::read_for(&translation, home).map_err(Unchanged::Wrong)?;
    Ok(Some(translation))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;
    use std::os::unix::fs::symlink;

    use serde_json::json;

    use super::*;
    use crate::settings::IDLE;
    use crate::testing::{TempDir, program};

    /// A machine in `scratch`: its `PATH` is `bin`, and its home `home`.
    fn machine(scratch: &TempDir) -> Around {
        Around {
            path: Some(scratch.join("bin").into_os_string()),
            home: Some(scratch.join("home")),
            root: scratch.join("root"),
            variables: std::collections::HashMap::new(),
        }
    }

    /// Writes `bytes` bytes as the file at `path`.
    fn written(path: &Path, bytes: usize) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0; bytes]).unwrap();
        path.to_path_buf()
    }

    /// The engine called `name`, as `entry` says it, of a human at
    /// `/home/me`.
    fn engine(name: &str, entry: &Value) -> Engine {
        Engine::of(name, Some(entry), Some(Path::new("/home/me"))).unwrap()
    }

    /// The engine Cox knows as `kind`, with nothing said of it.
    fn known(kind: Kind) -> Engine {
        Engine::of(kind.name(), None, None).unwrap()
    }

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    fn candidate(path: &str) -> Candidate {
        Candidate {
            source: Source::Path,
            path: PathBuf::from(path),
            version: None,
        }
    }

    fn model(id: &str) -> Model {
        Model {
            id: id.to_owned(),
            path: None,
            size: None,
            from: From::Served,
        }
    }

    #[test]
    fn the_engines_cox_knows_are_listed_by_their_names() {
        let names = Kind::ALL.map(Kind::name);
        assert_eq!(names, ["llama.cpp", "MLX", "Ollama", "LM Studio"]);
        for kind in Kind::ALL {
            assert_eq!(Kind::named(kind.name()), Some(kind));
        }
        assert_eq!(Kind::named("ollama"), None);
        assert_eq!(Kind::LlamaCpp.program(), Some("llama-server"));
        assert_eq!(Kind::Mlx.program(), Some("mlx_lm.server"));
        assert_eq!(Kind::Ollama.program(), None);
    }

    #[test]
    fn an_engine_is_read_as_its_entry_says_it() {
        assert_eq!(
            engine(
                "llama.cpp",
                &json!({"model": "~/models/a.gguf", "binary": "/opt/homebrew/bin/llama-server",
                    "args": ["-c", "16384"], "idle": 300, "dialect": "plamo", "later": 1}),
            ),
            Engine {
                name: "llama.cpp".to_owned(),
                how: How::Program {
                    kind: Kind::LlamaCpp,
                    binary: Some(PathBuf::from("/opt/homebrew/bin/llama-server")),
                    args: words(&["-c", "16384"]),
                    idle: Duration::from_mins(5),
                },
                model: Some("/home/me/models/a.gguf".to_owned()),
                dialect: Some(Dialect::Plamo),
            }
        );
        assert_eq!(
            known(Kind::Ollama).how,
            How::Serving {
                kind: Some(Kind::Ollama),
                url: "http://127.0.0.1:11434".to_owned(),
            }
        );
        assert_eq!(
            engine(
                "LM Studio",
                &json!({"url": "http://127.0.0.1:4321/v1/", "model": "pfnet/plamo"})
            )
            .serves_at(),
            Some("http://127.0.0.1:4321/v1")
        );
        assert_eq!(
            engine(
                "vLLM",
                &json!({"url": "http://pon-home:8000/v1", "model": "pfnet/plamo-3-translate-8b"})
            ),
            Engine {
                name: "vLLM".to_owned(),
                how: How::Serving {
                    kind: None,
                    url: "http://pon-home:8000/v1".to_owned(),
                },
                model: Some("pfnet/plamo-3-translate-8b".to_owned()),
                dialect: None,
            }
        );
        assert_eq!(
            engine(
                "kobold",
                &json!({"start": ["~/bin/koboldcpp", "--port", "{port}", "--model", "{model}"],
                    "models": "~/models"})
            )
            .how,
            How::Command {
                start: words(&[
                    "/home/me/bin/koboldcpp",
                    "--port",
                    "{port}",
                    "--model",
                    "{model}"
                ]),
                url: "http://127.0.0.1:{port}".to_owned(),
                models: Some(PathBuf::from("/home/me/models")),
                idle: IDLE,
            }
        );
    }

    #[test]
    fn an_entry_that_is_wrong_says_what_is_wrong_with_it() {
        let wrong = |name: &str, entry: Value| {
            Engine::of(name, Some(&entry), Some(Path::new("/home/me"))).unwrap_err()
        };
        assert!(wrong("llama.cpp", json!("llama-server")).contains("not an object"));
        assert!(wrong("llama.cpp", json!({"binary": "llama-server"})).contains("\"binary\""));
        assert!(wrong("llama.cpp", json!({"args": "-c 1"})).contains("\"args\""));
        assert!(wrong("llama.cpp", json!({"idle": 0})).contains("\"idle\""));
        assert!(wrong("llama.cpp", json!({"model": 3})).contains("\"model\""));
        assert!(wrong("llama.cpp", json!({"dialect": "gemma"})).contains("\"dialect\""));
        assert!(wrong("Ollama", json!({"url": "127.0.0.1:11434"})).contains("\"url\""));
        assert!(wrong("Ollama", json!({"url": "http://h:{port}"})).contains("{port}"));
        assert!(wrong("mine", json!({})).contains("neither"));
        assert!(wrong("mine", json!({"start": []})).contains("\"start\""));
        assert!(
            wrong("mine", json!({"start": ["serve"], "models": "models"})).contains("\"models\"")
        );
        assert!(wrong("mine", json!({"url": "http://h:{port}"})).contains("{port}"));
        assert!(Engine::of("mine", None, None).is_err());
        let homeless = Engine::of("llama.cpp", Some(&json!({"model": "~/a.gguf"})), None);
        assert!(homeless.unwrap_err().contains("home directory"));
    }

    #[test]
    fn llama_cpp_sees_the_gguf_files_of_the_folders_models_are_kept_in() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let home = scratch.join("home");
        let own = written(
            &home.join("models/llama.cpp/plamo/plamo-3-translate.gguf"),
            5,
        );
        written(&home.join("models/llama.cpp/plamo/mmproj-plamo.gguf"), 1);
        written(&home.join("models/notes.txt"), 1);
        written(&home.join("models/split/q-00001-of-00002.gguf"), 2);
        written(&home.join("models/split/q-00002-of-00002.gguf"), 2);
        written(&home.join("models/a/b/c/d/e/too-deep.gguf"), 1);
        let cached = written(&home.join("Library/Caches/llama.cpp/qwen.GGUF"), 7);
        let blob = written(
            &home.join(".cache/huggingface/hub/models--google--gemma-GGUF/blobs/abc"),
            9,
        );
        let snapshot =
            home.join(".cache/huggingface/hub/models--google--gemma-GGUF/snapshots/8c1f");
        fs::create_dir_all(&snapshot).unwrap();
        symlink(&blob, snapshot.join("gemma.gguf")).unwrap();
        let studio = written(
            &home.join(".lmstudio/models/pfnet/plamo-GGUF/plamo.Q8_0.gguf"),
            3,
        );
        // The same file by a link is the same model.
        symlink(&own, home.join("models/linked.gguf")).unwrap();

        let found = local_models(&known(Kind::LlamaCpp), &around);
        let said: Vec<(&str, Option<u64>, From)> = found
            .iter()
            .map(|model| (model.title(), model.size, model.from))
            .collect();
        assert_eq!(
            said,
            [
                ("linked.gguf", Some(5), From::Models),
                ("q-00001-of-00002.gguf", Some(2), From::Models),
                ("qwen.GGUF", Some(7), From::LlamaCache),
                ("gemma.gguf", Some(9), From::HuggingFace),
                ("plamo.Q8_0.gguf", Some(3), From::LmStudio),
            ]
        );
        assert_eq!(found[2].id, cached.to_string_lossy());
        assert_eq!(found[4].path.as_deref(), Some(studio.as_path()));

        let mut elsewhere = machine(&scratch);
        elsewhere
            .variables
            .insert(HF_HOME.to_owned(), scratch.join("hf").into_os_string());
        let gemma = |around: &Around| {
            let found = local_models(&known(Kind::LlamaCpp), around);
            found.iter().any(|model| model.from == From::HuggingFace)
        };
        assert!(!gemma(&elsewhere), "HF_HOME says where the cache is");
    }

    #[test]
    fn mlx_sees_the_repositories_that_hold_weights_and_no_gguf() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let hub = scratch.join("home/.cache/huggingface/hub");
        let mlx = hub.join("models--mlx-community--plamo-2-translate-4bit/snapshots/3ab9");
        written(&mlx.join("config.json"), 2);
        written(&mlx.join("model-00001.safetensors"), 40);
        written(&mlx.join("model-00002.safetensors"), 2);
        let gguf = hub.join("models--google--gemma-GGUF/snapshots/8c1f");
        written(&gguf.join("config.json"), 2);
        written(&gguf.join("gemma.gguf"), 9);
        written(
            &hub.join("models--org--bare/snapshots/1/model.safetensors"),
            1,
        );
        written(&hub.join("datasets--org--data/snapshots/1/config.json"), 1);

        assert_eq!(
            local_models(&known(Kind::Mlx), &around),
            [Model {
                id: "mlx-community/plamo-2-translate-4bit".to_owned(),
                path: Some(mlx),
                size: Some(42),
                from: From::HuggingFace,
            }]
        );
    }

    #[test]
    fn lm_studio_and_a_command_of_the_humans_see_the_files_of_their_folders() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let file = written(
            &scratch.join("home/.lmstudio/models/pfnet/plamo-3-translate-8b-GGUF/plamo.Q8_0.gguf"),
            3,
        );
        let found = local_models(&known(Kind::LmStudio), &around);
        assert_eq!(
            found,
            [Model {
                id: "pfnet/plamo-3-translate-8b-GGUF".to_owned(),
                path: Some(file),
                size: Some(3),
                from: From::LmStudio,
            }]
        );
        assert_eq!(found[0].title(), "pfnet/plamo-3-translate-8b-GGUF");
        assert_eq!(local_models(&known(Kind::Ollama), &around), []);

        let folder = scratch.join("mine");
        let kept = written(&folder.join("sub/a.gguf"), 4);
        let command = |models: Option<&Path>| Engine {
            name: "mine".to_owned(),
            how: How::Command {
                start: words(&["serve", "{model}"]),
                url: "http://127.0.0.1:{port}".to_owned(),
                models: models.map(Path::to_path_buf),
                idle: IDLE,
            },
            model: None,
            dialect: None,
        };
        let found = local_models(&command(Some(&folder)), &around);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].path.as_deref(), found[0].from),
            (Some(kept.as_path()), From::Folder)
        );
        assert_eq!(local_models(&command(None), &around), []);
    }

    #[test]
    fn the_programs_of_an_engine_are_found_on_the_path_and_beside_it() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let on_path = scratch.join("bin/llama-server");
        let brewed = scratch.join("root/opt/homebrew/bin/llama-server");
        let own = scratch.join("home/.local/bin/mlx_lm.server");
        let built = scratch.join("src/llama-server");
        for file in [&on_path, &brewed, &own, &built] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            program(file);
        }
        let paths = |engine: &Engine| -> Vec<PathBuf> {
            let found = binaries(engine, &around);
            found.into_iter().map(|found| found.path).collect()
        };
        assert_eq!(
            paths(&known(Kind::LlamaCpp)),
            [on_path.clone(), brewed.clone()]
        );
        assert_eq!(paths(&known(Kind::Mlx)), [own]);
        assert_eq!(paths(&known(Kind::Ollama)), Vec::<PathBuf>::new());

        // One the human chose that is found nowhere is among them.
        let chosen = Engine {
            how: How::Program {
                kind: Kind::LlamaCpp,
                binary: Some(built.clone()),
                args: Vec::new(),
                idle: IDLE,
            },
            ..known(Kind::LlamaCpp)
        };
        let found = binaries(&chosen, &around);
        assert_eq!(found[2].path, built);
        assert_eq!(found[2].source, Source::Other("Chosen"));
        assert_eq!(binary_in_use(&chosen, &found), Some(2));
        assert_eq!(binary_in_use(&known(Kind::LlamaCpp), &found), Some(0));

        let mine = engine(
            "mine",
            &json!({"start": ["llama-server", "--port", "{port}"]}),
        );
        assert_eq!(paths(&mine), [on_path]);
    }

    #[test]
    fn the_model_in_use_is_the_one_chosen_or_one_that_translates_or_the_first() {
        let models = [
            model("qwen3:8b"),
            model("hf.co/mmnga/plamo-2-translate-gguf:Q4_K_M"),
            model("translategemma:4b"),
        ];
        let ollama = |chosen: Option<&str>| Engine {
            model: chosen.map(str::to_owned),
            ..known(Kind::Ollama)
        };
        assert_eq!(model_in_use(&ollama(None), &models), Some(Pick::Found(1)));
        assert_eq!(
            model_in_use(&ollama(None), &models[..1]),
            Some(Pick::Found(0))
        );
        assert_eq!(
            model_in_use(&ollama(Some("translategemma:4b")), &models),
            Some(Pick::Found(2))
        );
        assert_eq!(
            model_in_use(&ollama(Some("gone:1b")), &models),
            Some(Pick::Written("gone:1b".to_owned()))
        );
        assert_eq!(model_in_use(&ollama(None), &[]), None);
    }

    #[test]
    fn llama_cpp_starts_the_program_found_with_the_model_found_as_its_name_tells() {
        let found = Found {
            binaries: vec![
                candidate("/opt/homebrew/bin/llama-server"),
                candidate("/src/llama-server"),
            ],
            models: vec![
                file(PathBuf::from("/m/qwen.gguf"), From::Models),
                file(
                    PathBuf::from("/m/plamo-3-translate-8b-Q4_K_M.gguf"),
                    From::Models,
                ),
            ],
            served: None,
        };
        let resolved = resolve(&known(Kind::LlamaCpp), &found).unwrap();
        assert_eq!(
            resolved,
            Server {
                url: "http://127.0.0.1:{port}".to_owned(),
                start: Some(Start {
                    command: words(&[
                        "/opt/homebrew/bin/llama-server",
                        "-m",
                        "/m/plamo-3-translate-8b-Q4_K_M.gguf",
                        "--host",
                        "127.0.0.1",
                        "--port",
                        "{port}",
                        "--jinja",
                        "--no-prefill-assistant",
                    ]),
                    idle: IDLE,
                }),
                model: None,
                dialect: Dialect::Plamo,
            }
        );
        assert_eq!(State::of(&known(Kind::LlamaCpp), &found), State::OnDemand);

        let chosen = engine(
            "llama.cpp",
            &json!({"model": "/m/qwen.gguf", "binary": "/src/llama-server",
                "args": ["-c", "16384"], "idle": 30}),
        );
        let start = resolve(&chosen, &found).unwrap().start.unwrap();
        assert_eq!(
            start.command,
            words(&[
                "/src/llama-server",
                "-m",
                "/m/qwen.gguf",
                "--host",
                "127.0.0.1",
                "--port",
                "{port}",
                "--jinja",
                "-c",
                "16384",
            ])
        );
        assert_eq!(start.idle, Duration::from_secs(30));

        // The dialect the settings say goes ahead of the model's name.
        let said = engine("llama.cpp", &json!({"dialect": "chat"}));
        assert_eq!(resolve(&said, &found).unwrap().dialect, Dialect::Chat);
        // A program chosen that is gone gives way to the first found, and
        // a model written by hand is started with though it is not found.
        let gone = engine(
            "llama.cpp",
            &json!({"binary": "/gone/llama-server", "model": "/elsewhere/x.gguf"}),
        );
        let command = resolve(&gone, &found).unwrap().start.unwrap().command;
        assert_eq!(command[0], "/opt/homebrew/bin/llama-server");
        assert_eq!(command[2], "/elsewhere/x.gguf");
    }

    #[test]
    fn an_engine_with_nothing_found_says_what_it_lacks() {
        let llama = known(Kind::LlamaCpp);
        let nothing = Found::default();
        assert_eq!(resolve(&llama, &nothing), Err(Wrong::NoBinary));
        assert_eq!(State::of(&llama, &nothing), State::NotFound);
        assert_eq!(
            Wrong::NoBinary.said_of(&llama),
            "llama.cpp has no llama-server on this machine to start"
        );
        let no_models = Found {
            binaries: vec![candidate("/bin/llama-server")],
            ..Found::default()
        };
        assert_eq!(resolve(&llama, &no_models), Err(Wrong::NoModels));
        assert_eq!(State::of(&llama, &no_models), State::NoModels);
        assert_eq!(
            Wrong::NoModels.said_of(&llama),
            "llama.cpp has no model to translate with"
        );

        let ollama = known(Kind::Ollama);
        let down = Found {
            served: Some(Err("connection refused".to_owned())),
            ..Found::default()
        };
        let wrong = resolve(&ollama, &down).unwrap_err();
        assert_eq!(
            wrong.said_of(&ollama),
            "Ollama does not answer at http://127.0.0.1:11434: connection refused"
        );
        assert_eq!(State::of(&ollama, &down), State::NotRunning);
        let empty = Found {
            served: Some(Ok(Some("0.13.5".to_owned()))),
            ..Found::default()
        };
        assert_eq!(resolve(&ollama, &empty), Err(Wrong::NoModels));
        assert_eq!(State::of(&ollama, &empty), State::NoModels);

        // With a model chosen, one that does not answer is still asked,
        // and says so itself; the screen says that it does not run.
        let chosen = engine("Ollama", &json!({"model": "translategemma:4b"}));
        assert!(resolve(&chosen, &down).is_ok());
        assert_eq!(State::of(&chosen, &down), State::NotRunning);
    }

    #[test]
    fn a_server_that_runs_already_is_asked_for_the_model_by_its_id() {
        let serves = Found {
            models: vec![model("qwen3:8b"), model("translategemma:4b")],
            served: Some(Ok(None)),
            ..Found::default()
        };
        let ollama = engine("Ollama", &json!({"model": "translategemma:4b"}));
        assert_eq!(
            resolve(&ollama, &serves),
            Ok(Server {
                url: "http://127.0.0.1:11434".to_owned(),
                start: None,
                model: Some("translategemma:4b".to_owned()),
                dialect: Dialect::Chat,
            })
        );
        assert_eq!(State::of(&ollama, &serves), State::Running);

        let vllm = engine("vLLM", &json!({"url": "http://pon-home:8000/v1"}));
        let plamo = Found {
            models: vec![model("pfnet/plamo-3-translate-8b")],
            served: Some(Ok(None)),
            ..Found::default()
        };
        let resolved = resolve(&vllm, &plamo).unwrap();
        assert_eq!(
            (resolved.model.as_deref(), resolved.dialect),
            (Some("pfnet/plamo-3-translate-8b"), Dialect::Plamo)
        );
        // One of the human's own that lists nothing may need no model.
        let lists_nothing = Found {
            served: Some(Ok(None)),
            ..Found::default()
        };
        assert_eq!(resolve(&vllm, &lists_nothing).unwrap().model, None);
        assert_eq!(State::of(&vllm, &lists_nothing), State::Running);
    }

    #[test]
    fn a_command_of_the_humans_is_started_with_the_model_where_it_says_so() {
        let kobold = engine(
            "kobold",
            &json!({"start": ["koboldcpp", "--port", "{port}", "--model", "{model}"],
                "models": "~/models", "idle": 60}),
        );
        let found = Found {
            binaries: vec![candidate("/bin/koboldcpp")],
            models: vec![file(PathBuf::from("/home/me/models/a.gguf"), From::Folder)],
            served: None,
        };
        assert_eq!(
            resolve(&kobold, &found),
            Ok(Server {
                url: "http://127.0.0.1:{port}".to_owned(),
                start: Some(Start {
                    command: words(&[
                        "koboldcpp",
                        "--port",
                        "{port}",
                        "--model",
                        "/home/me/models/a.gguf"
                    ]),
                    idle: Duration::from_mins(1),
                }),
                model: Some("/home/me/models/a.gguf".to_owned()),
                dialect: Dialect::Chat,
            })
        );
        assert_eq!(State::of(&kobold, &found), State::OnDemand);
        let no_models = Found {
            binaries: found.binaries.clone(),
            ..Found::default()
        };
        assert_eq!(resolve(&kobold, &no_models), Err(Wrong::NoModels));
        assert_eq!(
            State::of(
                &kobold,
                &Found {
                    binaries: Vec::new(),
                    ..found
                }
            ),
            State::NotFound
        );

        // One that names its model itself needs none found.
        let fixed = engine("fixed", &json!({"start": ["serve", "--port", "{port}"]}));
        let resolved = resolve(&fixed, &no_models).unwrap();
        assert_eq!(resolved.model, None);
    }

    /// A server that answers each path of `answers` with its body, and
    /// any other with 404, at the address it gives.
    fn serving(answers: &'static [(&'static str, &'static str)]) -> String {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut asks = String::new();
                let mut lines = BufReader::new(&stream);
                let _ = lines.read_line(&mut asks);
                loop {
                    let mut header = String::new();
                    let read = lines.read_line(&mut header);
                    if read.is_err() || header.trim().is_empty() {
                        break;
                    }
                }
                let path = asks.split(' ').nth(1).unwrap_or_default();
                let answer = answers.iter().find(|(answers, _)| *answers == path);
                let (status, body) =
                    answer.map_or(("404 Not Found", "{}"), |(_, body)| ("200 OK", *body));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        url
    }

    #[test]
    fn ollama_says_its_models_and_its_version() {
        let url = serving(&[
            (
                "/api/tags",
                r#"{"models": [{"name": "translategemma:4b", "size": 3300000000},
                    {"name": "qwen3:8b", "size": 5200000000}]}"#,
            ),
            ("/api/version", r#"{"version": "0.13.5"}"#),
        ]);
        let said = served(Some(Kind::Ollama), &format!("{url}/v1/")).unwrap();
        assert_eq!(said.version.as_deref(), Some("0.13.5"));
        assert_eq!(
            said.models,
            [
                Model {
                    id: "translategemma:4b".to_owned(),
                    path: None,
                    size: Some(3_300_000_000),
                    from: From::Ollama,
                },
                Model {
                    id: "qwen3:8b".to_owned(),
                    path: None,
                    size: Some(5_200_000_000),
                    from: From::Ollama,
                },
            ]
        );
    }

    #[test]
    fn a_server_that_speaks_openais_api_says_its_models_at_v1_models() {
        let url = serving(&[(
            "/v1/models",
            r#"{"data": [{"id": "pfnet/plamo-3-translate-8b"}, {"object": "model"}]}"#,
        )]);
        for kind in [None, Some(Kind::LmStudio)] {
            let said = served(kind, &url).unwrap();
            assert_eq!(said.models, [model("pfnet/plamo-3-translate-8b")]);
            assert_eq!(said.version, None);
        }
        // Ollama's own paths are not there.
        let refused = served(Some(Kind::Ollama), &url).unwrap_err();
        assert!(refused.contains("404"), "{refused}");
    }

    #[test]
    fn lm_studio_that_does_not_answer_lists_the_files_it_downloaded() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        written(
            &scratch.join("home/.lmstudio/models/pfnet/plamo-GGUF/plamo.gguf"),
            3,
        );
        let closed = {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        let studio = engine("LM Studio", &json!({ "url": closed }));
        let found = look(&studio, &around);
        assert!(matches!(found.served, Some(Err(_))), "{found:?}");
        assert_eq!(found.models[0].id, "pfnet/plamo-GGUF");
        assert_eq!(State::of(&studio, &found), State::NotRunning);

        let url = serving(&[("/v1/models", r#"{"data": [{"id": "served"}]}"#)]);
        let studio = engine("LM Studio", &json!({ "url": url }));
        let found = look(&studio, &around);
        assert_eq!(found.served, Some(Ok(None)));
        assert_eq!(found.models, [model("served")]);
    }

    /// What the settings screen lists of `kept`, each engine past those
    /// Cox knows by its name, where it is from and whether it reads.
    fn listed(kept: &Value) -> (Listed, Vec<(String, Origin, bool)>) {
        let listed = Listed::of(Some(kept), Some(Path::new("/home/me")));
        let own = listed.engines[Kind::ALL.len()..].iter();
        let own = own.map(|entry| (entry.name.clone(), entry.origin, entry.engine.is_ok()));
        (listed.clone(), own.collect())
    }

    #[test]
    fn the_screen_lists_the_engines_cox_knows_then_the_humans_then_the_server() {
        let (nothing, own) = listed(&json!({}));
        assert_eq!((nothing.language.as_str(), nothing.off), ("", false));
        assert_eq!(nothing.uses, Uses::Default);
        assert_eq!(nothing.engines.len(), Kind::ALL.len());
        assert_eq!(own, []);

        let (kept, own) = listed(&json!({
            "language": " Japanese ", "off": true, "engine": "llama.cpp",
            "engines": {
                "llama.cpp": {"model": "/m/a.gguf"},
                "vLLM": {"url": "http://h:8000/v1"},
                "broken": {},
            },
            "server": {"url": "http://127.0.0.1:1234", "style": "plamo"},
        }));
        assert_eq!((kept.language.as_str(), kept.off), ("Japanese", true));
        assert_eq!(kept.uses, Uses::Engine("llama.cpp".to_owned()));
        assert_eq!(
            kept.engines[0].engine.as_ref().unwrap().model.as_deref(),
            Some("/m/a.gguf")
        );
        assert_eq!(
            own,
            [
                ("vLLM".to_owned(), Origin::Added, true),
                ("broken".to_owned(), Origin::Added, false),
                ("Server".to_owned(), Origin::Server, true),
            ]
        );
        let server = kept.engines.last().unwrap().engine.as_ref().unwrap();
        assert_eq!(server.serves_at(), Some("http://127.0.0.1:1234"));
        assert_eq!(server.dialect, Some(Dialect::Plamo));

        // The server alone is the one in use, as before there were engines.
        let (legacy, _) = listed(&json!({"language": "ja", "server": {"start": ["serve"]}}));
        assert_eq!(legacy.uses, Uses::Engine("Server".to_owned()));
        let (by_agent, _) = listed(&json!({"language": "ja", "agent": "Codex"}));
        assert_eq!(by_agent.uses, Uses::Agent("Codex".to_owned()));
        // An engine of the human's that has its name leaves it another.
        let (twice, own) = listed(&json!({
            "engines": {"Server": {"url": "http://h"}},
            "server": {"url": "http://127.0.0.1:1234"},
        }));
        assert_eq!(twice.uses, Uses::Engine("Server 2".to_owned()));
        assert_eq!(own[1].0, "Server 2");
    }

    /// `kept` as `change` leaves it.
    fn after(kept: &Value, change: Change) -> Result<Option<Value>, Unchanged> {
        changed(Some(kept.clone()), change, Some(Path::new("/home/me")))
    }

    fn set(engine: &str, key: Key, value: Value) -> Change {
        Change::Set {
            engine: engine.to_owned(),
            key,
            value: Some(value),
        }
    }

    #[test]
    fn a_change_keeps_what_else_the_translation_holds() {
        let kept = json!({
            "language": "Japanese", "note": "mine",
            "engines": {"llama.cpp": {"args": ["-c", "16384"], "threads": 4}},
        });
        let chosen = after(
            &kept,
            set("llama.cpp", Key::Model, json!("~/models/a.gguf")),
        );
        assert_eq!(
            chosen.unwrap(),
            Some(json!({
                "language": "Japanese", "note": "mine",
                "engines": {"llama.cpp": {"args": ["-c", "16384"], "threads": 4,
                    "model": "~/models/a.gguf"}},
            }))
        );
        let used = after(&kept, Change::Use(Uses::Engine("llama.cpp".to_owned())));
        assert_eq!(used.unwrap().unwrap()["engine"], "llama.cpp");
        let off = after(&kept, Change::Off(true)).unwrap().unwrap();
        assert_eq!(off["off"], true);
        assert_eq!(off["engines"], kept["engines"]);
        // Using something turns translating on again.
        let on = after(&off, Change::Use(Uses::Agent("Codex".to_owned())));
        assert_eq!(
            on.unwrap(),
            Some(json!({
                "language": "Japanese", "note": "mine", "agent": "Codex",
                "engines": kept["engines"],
            }))
        );
        // An engine Cox knows needs no entry: its first choice makes one,
        // and its last key takes the entry, and the list, with it.
        let bare = json!({"language": "Japanese"});
        let first = after(&bare, set("Ollama", Key::Model, json!("qwen3:8b")));
        let first = first.unwrap().unwrap();
        assert_eq!(first["engines"], json!({"Ollama": {"model": "qwen3:8b"}}));
        let unset = Change::Set {
            engine: "Ollama".to_owned(),
            key: Key::Model,
            value: None,
        };
        assert_eq!(after(&first, unset).unwrap(), Some(bare.clone()));
        // No language turns translating off, and keeps the rest.
        let unnamed = after(&kept, Change::Language(" ".to_owned())).unwrap();
        assert_eq!(
            unnamed,
            Some(json!({"note": "mine", "engines": kept["engines"]}))
        );
        assert_eq!(after(&bare, Change::Language(String::new())).unwrap(), None);
        let named = changed(None, Change::Language(" French ".to_owned()), None);
        assert_eq!(named.unwrap(), Some(json!({"language": "French"})));
    }

    #[test]
    fn a_change_that_cox_could_not_read_is_refused_and_says_why() {
        let kept = json!({"language": "Japanese", "engines": {"mine": {"url": "http://h"}}});
        let refused = |change: Change| after(&kept, change).unwrap_err().to_string();
        assert_eq!(
            refused(set("llama.cpp", Key::Binary, json!("llama-server"))),
            "Cox cannot translate so: an engine's \"binary\" is not a path from / or ~/."
        );
        assert_eq!(
            refused(set("mine", Key::Url, json!("h:1234"))),
            "Cox cannot translate so: an engine's \"url\" is not an address from http:// or \
             https://."
        );
        assert_eq!(
            refused(set("gone", Key::Model, json!("a"))),
            "settings.json lists no engine of that name now."
        );
        assert_eq!(
            refused(Change::Use(Uses::Engine("gone".to_owned()))),
            "settings.json lists no engine of that name now."
        );
        assert_eq!(
            refused(Change::Remove("gone".to_owned())),
            "settings.json lists no engine of that name now."
        );
        let add = |name: &str, how: Adds| Change::Add {
            name: name.to_owned(),
            how,
        };
        let url = || Adds::Url("http://h:8000/v1".to_owned());
        assert_eq!(refused(add(" ", url())), "Name the engine.");
        for taken in ["mine", "Ollama"] {
            assert_eq!(
                refused(add(taken, url())),
                "An engine has that name already."
            );
        }
        assert!(refused(add("other", Adds::Url("h".to_owned()))).contains("\"url\""));
        let no_command = Adds::Command {
            start: Vec::new(),
            models: None,
        };
        assert!(refused(add("other", no_command)).contains("\"start\""));
        let unnamed = after(&json!({}), Change::Use(Uses::Default)).unwrap_err();
        assert_eq!(unnamed.to_string(), "Name the language first.");
    }

    #[test]
    fn an_engine_of_the_humans_is_added_and_removed() {
        let kept = json!({"language": "Japanese", "engine": "vLLM",
            "engines": {"vLLM": {"url": "http://h:8000/v1", "note": 1}}});
        let add = Change::Add {
            name: " kobold ".to_owned(),
            how: Adds::Command {
                start: words(&["koboldcpp", "--port", "{port}", "--model", "{model}"]),
                models: Some(" ~/models ".to_owned()),
            },
        };
        let added = after(&kept, add).unwrap().unwrap();
        assert_eq!(
            added["engines"]["kobold"],
            json!({"start": ["koboldcpp", "--port", "{port}", "--model", "{model}"],
                "models": "~/models"})
        );
        assert_eq!(added["engines"]["vLLM"], kept["engines"]["vLLM"]);
        // The one in use, removed, leaves the agent a new chat talks to.
        let removed = after(&added, Change::Remove("vLLM".to_owned())).unwrap();
        let removed = removed.unwrap();
        assert_eq!(removed.get("engine"), None);
        assert_eq!(removed["engines"].as_object().unwrap().len(), 1);
        let none = after(&removed, Change::Remove("kobold".to_owned())).unwrap();
        assert_eq!(none, Some(json!({"language": "Japanese"})));
    }

    #[test]
    fn the_server_of_before_stays_as_it_is_until_the_settings_must_say_more_of_it() {
        let server = json!({"start": ["serve", "--port", "{port}"], "idle": 60,
            "model": "plamo", "style": "plamo", "threads": 4});
        let kept = json!({"language": "Japanese", "command": ["old"], "server": server});
        let engine = || Uses::Engine("Server".to_owned());
        // Another engine in use leaves it listed, and it is used again.
        let other = after(&kept, Change::Use(Uses::Engine("Ollama".to_owned())));
        let other = other.unwrap().unwrap();
        assert_eq!(
            other,
            json!({"language": "Japanese", "engine": "Ollama", "server": server})
        );
        let back = after(&other, Change::Use(engine())).unwrap().unwrap();
        assert_eq!(back, json!({"language": "Japanese", "server": server}));

        // An agent and a server are not named together: it moves among
        // the engines, where it is listed as before.
        let moved = json!({"start": ["serve", "--port", "{port}"], "idle": 60,
            "model": "plamo", "dialect": "plamo", "threads": 4});
        let by_agent = after(&kept, Change::Use(Uses::Agent("Codex".to_owned())));
        assert_eq!(
            by_agent.unwrap(),
            Some(json!({"language": "Japanese", "agent": "Codex",
                "engines": {"Server": moved}}))
        );
        let by_default = after(&kept, Change::Use(Uses::Default)).unwrap().unwrap();
        assert_eq!(by_default["engines"]["Server"], moved);
        assert_eq!(Listed::of(Some(&by_default), None).uses, Uses::Default);

        // A change of it moves it too, still in use.
        let changed = after(&kept, set("Server", Key::Model, json!("plamo-3")));
        let changed = changed.unwrap().unwrap();
        assert_eq!(changed["engine"], "Server");
        assert_eq!(changed.get("server"), None);
        assert_eq!(changed["engines"]["Server"]["model"], "plamo-3");
        assert_eq!(changed["engines"]["Server"]["threads"], 4);
        // Not in use, it stays so.
        let aside = after(&other, set("Server", Key::Idle, json!(30)));
        assert_eq!(aside.unwrap().unwrap()["engine"], "Ollama");

        let removed = after(&kept, Change::Remove("Server".to_owned()));
        assert_eq!(removed.unwrap(), Some(json!({"language": "Japanese"})));
    }
}
