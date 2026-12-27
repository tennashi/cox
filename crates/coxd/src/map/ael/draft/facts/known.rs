//! What Cox knows by name, as data: the path segments and name parts
//! that say a candidate is by default left out, the dependencies and the
//! infrastructure resources that say a store or something outside, the
//! images of a compose file that are stores, and the hosts that say
//! nothing.

use super::{DeploymentKind, Hint, StoreKind};

/// The folders `ael` leaves out by itself, wherever they are.
const UNREAD_FOLDERS: [&str; 10] = [
    ".git",
    "node_modules",
    "vendor",
    "target",
    "tests",
    "test",
    "benches",
    "bench",
    "examples",
    "docs",
];

/// The extensions of the source files `ael` reads.
const SOURCE: [&str; 11] = [
    "rs", "c", "h", "go", "py", "ts", "tsx", "js", "jsx", "mjs", "cjs",
];

/// Whether `ael` reads the file `path` as source: one of its languages,
/// in none of the folders it leaves out, and not named as a test.
pub(crate) fn is_source(path: &str) -> bool {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    if !SOURCE.contains(&extension) {
        return false;
    }
    let unread = folders
        .split('/')
        .any(|folder| UNREAD_FOLDERS.contains(&folder));
    let test = stem.starts_with("test_")
        || stem.ends_with("_test")
        || stem.contains(".test")
        || stem.contains(".spec")
        || stem.contains("_test.");
    !unread && !test
}

/// The folders that say what is under them is by default left out.
const SEGMENTS: [(&str, Hint); 31] = [
    ("e2e", Hint::Tests),
    ("testdata", Hint::Tests),
    ("fixtures", Hint::Tests),
    ("testing", Hint::Tests),
    ("__tests__", Hint::Tests),
    ("__mocks__", Hint::Tests),
    ("mocks", Hint::Tests),
    ("stories", Hint::Tests),
    (".storybook", Hint::Tests),
    ("tools", Hint::DeveloperTool),
    ("tool", Hint::DeveloperTool),
    ("dev", Hint::DeveloperTool),
    ("scripts", Hint::DeveloperTool),
    ("script", Hint::DeveloperTool),
    ("xtask", Hint::DeveloperTool),
    ("ci", Hint::DeveloperTool),
    (".github", Hint::DeveloperTool),
    (".circleci", Hint::DeveloperTool),
    ("hack", Hint::DeveloperTool),
    ("infrastructure", Hint::Infrastructure),
    ("infra", Hint::Infrastructure),
    ("terraform", Hint::Infrastructure),
    ("deploy", Hint::Infrastructure),
    ("k8s", Hint::Infrastructure),
    ("helm", Hint::Infrastructure),
    ("documents", Hint::Documents),
    ("doc", Hint::Documents),
    ("generated", Hint::Generated),
    ("gen", Hint::Generated),
    ("third_party", Hint::Generated),
    ("vendored", Hint::Generated),
];

/// The words of a name that say what is named is by default left out.
const NAME_PARTS: [(&str, Hint); 14] = [
    ("fake", Hint::TestStandIn),
    ("mock", Hint::TestStandIn),
    ("stub", Hint::TestStandIn),
    ("dummy", Hint::TestStandIn),
    ("conformance", Hint::TestStandIn),
    ("sim", Hint::TestStandIn),
    ("simulator", Hint::TestStandIn),
    ("emulator", Hint::TestStandIn),
    ("e2e", Hint::Tests),
    ("testdata", Hint::Tests),
    ("fixtures", Hint::Tests),
    ("xtask", Hint::DeveloperTool),
    ("devtool", Hint::DeveloperTool),
    ("devtools", Hint::DeveloperTool),
];

/// The words of `name`: what its letters and digits spell between
/// anything else, and between a small letter and a capital, in small
/// letters.
pub(crate) fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut small = false;
    for c in name.chars() {
        let ends = !c.is_ascii_alphanumeric() || (c.is_ascii_uppercase() && small);
        if ends && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        small = c.is_ascii_lowercase() || c.is_ascii_digit();
        if c.is_ascii_alphanumeric() {
            word.push(c.to_ascii_lowercase());
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// `name` in `snake_case`, starting with a letter.
pub(crate) fn snake(name: &str) -> String {
    let snake = words(name).join("_");
    if snake.starts_with(|c: char| c.is_ascii_digit()) {
        format!("n{snake}")
    } else {
        snake
    }
}

/// The reasons the folders of `path` and the words of `name` give to
/// leave out what is there, each once, in order.
pub(crate) fn hints(path: &str, name: &str) -> Vec<Hint> {
    let folders = path.split('/').filter(|folder| !folder.is_empty());
    let of_folders = folders.filter_map(|folder| {
        let known = SEGMENTS.iter().find(|(segment, _)| *segment == folder);
        known.map(|(_, hint)| *hint)
    });
    let words = words(name);
    let of_name = words.iter().filter_map(|word| {
        let known = NAME_PARTS.iter().find(|(part, _)| part == word);
        known.map(|(_, hint)| *hint)
    });
    let mut hints: Vec<Hint> = of_folders.chain(of_name).collect();
    hints.sort_unstable();
    hints.dedup();
    hints
}

/// Whether what is at `path` is of the tests: a file named as a test
/// or a story, or one in a folder of them, tells nothing of what the
/// system talks to.
pub(crate) fn tested(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let named = words(name).iter().any(|word| {
        matches!(
            word.as_str(),
            "test" | "tests" | "testing" | "stories" | "mock" | "mocks"
        )
    });
    named || hints(path, "").contains(&Hint::Tests)
}

/// Whether what is at `path` only runs on a developer's machine or in
/// the tests: a stack or a tool there is no deployment of the system.
pub(crate) fn development(path: &str) -> bool {
    tested(path) || hints(path, "").contains(&Hint::DeveloperTool)
}

/// The client of Prisma, which reaches the database its schema names.
pub(crate) const PRISMA: &str = "@prisma/client";

/// The engine a Prisma schema's data source names as its `provider`.
pub(crate) fn provider(provider: &str) -> Option<&'static str> {
    match provider {
        "postgresql" | "postgres" | "cockroachdb" => Some("postgresql"),
        "mysql" => Some("mysql"),
        "sqlite" => Some("sqlite"),
        "mongodb" => Some("mongodb"),
        _ => None,
    }
}

/// What a dependency, or an infrastructure resource, says is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Known {
    /// A store of data, of an engine.
    Store(StoreKind, &'static str),
    /// Something outside the system, by a name a reader knows.
    Outside(&'static str),
    /// Where a program runs.
    Deployment(DeploymentKind),
}

/// The dependencies that say a store, or a service outside: each by its
/// name, or by what its name starts with before a `*`.
const DEPENDENCIES: [(&str, Known); 62] = [
    ("rusqlite", Known::Store(StoreKind::Db, "sqlite")),
    ("sqlx", Known::Store(StoreKind::Db, "sql")),
    ("diesel", Known::Store(StoreKind::Db, "sql")),
    ("tokio-postgres", Known::Store(StoreKind::Db, "postgresql")),
    ("sea-orm", Known::Store(StoreKind::Db, "sql")),
    ("pg", Known::Store(StoreKind::Db, "postgresql")),
    ("postgres", Known::Store(StoreKind::Db, "postgresql")),
    (PRISMA, Known::Store(StoreKind::Db, "sql")),
    ("mysql2", Known::Store(StoreKind::Db, "mysql")),
    ("mongodb", Known::Store(StoreKind::Db, "mongodb")),
    ("mongoose", Known::Store(StoreKind::Db, "mongodb")),
    ("better-sqlite3", Known::Store(StoreKind::Db, "sqlite")),
    ("bun:sqlite", Known::Store(StoreKind::Db, "sqlite")),
    ("drizzle-orm", Known::Store(StoreKind::Db, "sql")),
    (
        "github.com/lib/pq",
        Known::Store(StoreKind::Db, "postgresql"),
    ),
    (
        "github.com/jackc/pgx",
        Known::Store(StoreKind::Db, "postgresql"),
    ),
    (
        "github.com/mattn/go-sqlite3",
        Known::Store(StoreKind::Db, "sqlite"),
    ),
    ("modernc.org/sqlite", Known::Store(StoreKind::Db, "sqlite")),
    ("gorm.io/gorm", Known::Store(StoreKind::Db, "sql")),
    (
        "go.mongodb.org/mongo-driver",
        Known::Store(StoreKind::Db, "mongodb"),
    ),
    (
        "cloud.google.com/go/firestore",
        Known::Store(StoreKind::Db, "firestore"),
    ),
    (
        "@google-cloud/firestore",
        Known::Store(StoreKind::Db, "firestore"),
    ),
    (
        "cloud.google.com/go/spanner",
        Known::Store(StoreKind::Db, "spanner"),
    ),
    (
        "@aws-sdk/client-dynamodb",
        Known::Store(StoreKind::Db, "dynamodb"),
    ),
    (
        "cloud.google.com/go/storage",
        Known::Store(StoreKind::Bucket, "cloud_storage"),
    ),
    (
        "@google-cloud/storage",
        Known::Store(StoreKind::Bucket, "cloud_storage"),
    ),
    ("@aws-sdk/client-s3", Known::Store(StoreKind::Bucket, "s3")),
    ("aws-sdk-s3", Known::Store(StoreKind::Bucket, "s3")),
    (
        "cloud.google.com/go/cloudtasks",
        Known::Store(StoreKind::Queue, "cloud_tasks"),
    ),
    (
        "google.golang.org/api/cloudtasks",
        Known::Store(StoreKind::Queue, "cloud_tasks"),
    ),
    (
        "@google-cloud/tasks",
        Known::Store(StoreKind::Queue, "cloud_tasks"),
    ),
    (
        "cloud.google.com/go/pubsub",
        Known::Store(StoreKind::Queue, "pubsub"),
    ),
    (
        "@google-cloud/pubsub",
        Known::Store(StoreKind::Queue, "pubsub"),
    ),
    ("@aws-sdk/client-sqs", Known::Store(StoreKind::Queue, "sqs")),
    ("bullmq", Known::Store(StoreKind::Queue, "redis")),
    ("amqplib", Known::Store(StoreKind::Queue, "rabbitmq")),
    ("kafkajs", Known::Store(StoreKind::Queue, "kafka")),
    ("redis", Known::Store(StoreKind::Cache, "redis")),
    ("ioredis", Known::Store(StoreKind::Cache, "redis")),
    (
        "github.com/redis/go-redis",
        Known::Store(StoreKind::Cache, "redis"),
    ),
    ("stripe", Known::Outside("Stripe")),
    ("github.com/stripe/stripe-go", Known::Outside("Stripe")),
    ("octocrab", Known::Outside("GitHub")),
    ("@octokit/*", Known::Outside("GitHub")),
    ("github.com/google/go-github", Known::Outside("GitHub")),
    ("@sentry/*", Known::Outside("Sentry")),
    ("sentry", Known::Outside("Sentry")),
    ("github.com/getsentry/sentry-go", Known::Outside("Sentry")),
    ("openai", Known::Outside("OpenAI")),
    ("async-openai", Known::Outside("OpenAI")),
    ("@anthropic-ai/sdk", Known::Outside("Anthropic")),
    (
        "github.com/anthropics/anthropic-sdk-go",
        Known::Outside("Anthropic"),
    ),
    ("google.golang.org/genai", Known::Outside("Google Gemini")),
    ("@google/genai", Known::Outside("Google Gemini")),
    ("web-push", Known::Outside("Web Push")),
    (
        "opentelemetry-otlp",
        Known::Outside("OpenTelemetry collector"),
    ),
    (
        "@opentelemetry/exporter-trace-otlp-http",
        Known::Outside("OpenTelemetry collector"),
    ),
    ("firebase-admin", Known::Outside("Firebase")),
    ("twilio", Known::Outside("Twilio")),
    ("@slack/web-api", Known::Outside("Slack")),
    ("nodemailer", Known::Outside("Mail server")),
    ("@sendgrid/mail", Known::Outside("SendGrid")),
];

/// The infrastructure resources that say where a program runs, a store,
/// or a service outside, by their type, or by what it starts with before
/// a `*`.
const RESOURCES: [(&str, Known); 33] = [
    (
        "google_cloud_run_v2_service",
        Known::Deployment(DeploymentKind::Service),
    ),
    (
        "google_cloud_run_service",
        Known::Deployment(DeploymentKind::Service),
    ),
    (
        "google_cloud_run_v2_job",
        Known::Deployment(DeploymentKind::Job),
    ),
    (
        "google_cloud_scheduler_job",
        Known::Deployment(DeploymentKind::Scheduled),
    ),
    (
        "aws_ecs_service",
        Known::Deployment(DeploymentKind::Service),
    ),
    (
        "aws_apprunner_service",
        Known::Deployment(DeploymentKind::Service),
    ),
    (
        "aws_lambda_function",
        Known::Deployment(DeploymentKind::Service),
    ),
    (
        "aws_batch_job_definition",
        Known::Deployment(DeploymentKind::Job),
    ),
    (
        "aws_scheduler_schedule",
        Known::Deployment(DeploymentKind::Scheduled),
    ),
    (
        "aws_cloudwatch_event_rule",
        Known::Deployment(DeploymentKind::Scheduled),
    ),
    (
        "google_sql_database",
        Known::Store(StoreKind::Db, "cloud_sql"),
    ),
    (
        "google_firestore_database",
        Known::Store(StoreKind::Db, "firestore"),
    ),
    (
        "google_spanner_database",
        Known::Store(StoreKind::Db, "spanner"),
    ),
    (
        "google_bigquery_dataset",
        Known::Store(StoreKind::Db, "bigquery"),
    ),
    ("aws_db_instance", Known::Store(StoreKind::Db, "rds")),
    ("aws_rds_cluster", Known::Store(StoreKind::Db, "rds")),
    (
        "aws_dynamodb_table",
        Known::Store(StoreKind::Db, "dynamodb"),
    ),
    (
        "google_storage_bucket",
        Known::Store(StoreKind::Bucket, "cloud_storage"),
    ),
    ("aws_s3_bucket", Known::Store(StoreKind::Bucket, "s3")),
    (
        "google_cloud_tasks_queue",
        Known::Store(StoreKind::Queue, "cloud_tasks"),
    ),
    (
        "google_pubsub_topic",
        Known::Store(StoreKind::Queue, "pubsub"),
    ),
    ("aws_sqs_queue", Known::Store(StoreKind::Queue, "sqs")),
    ("aws_sns_topic", Known::Store(StoreKind::Queue, "sns")),
    (
        "google_redis_instance",
        Known::Store(StoreKind::Cache, "redis"),
    ),
    (
        "aws_elasticache_cluster",
        Known::Store(StoreKind::Cache, "redis"),
    ),
    ("google_kms_crypto_key", Known::Outside("Cloud KMS")),
    ("aws_kms_key", Known::Outside("AWS KMS")),
    ("google_iap_*", Known::Outside("Identity-Aware Proxy")),
    (
        "google_artifact_registry_repository",
        Known::Outside("Artifact Registry"),
    ),
    (
        "google_cloud_scheduler_job",
        Known::Outside("Cloud Scheduler"),
    ),
    ("aws_cognito_user_pool", Known::Outside("Amazon Cognito")),
    ("aws_ses_domain_identity", Known::Outside("Amazon SES")),
    (
        "google_identity_platform_config",
        Known::Outside("Identity Platform"),
    ),
];

/// The images of a compose file that are stores, by the image's name
/// without its registry and its tag.
const IMAGES: [(&str, StoreKind, &str); 11] = [
    ("postgres", StoreKind::Db, "postgresql"),
    ("mysql", StoreKind::Db, "mysql"),
    ("mariadb", StoreKind::Db, "mysql"),
    ("mongo", StoreKind::Db, "mongodb"),
    ("redis", StoreKind::Cache, "redis"),
    ("valkey", StoreKind::Cache, "redis"),
    ("memcached", StoreKind::Cache, "memcached"),
    ("rabbitmq", StoreKind::Queue, "rabbitmq"),
    ("nats", StoreKind::Queue, "nats"),
    ("minio", StoreKind::Bucket, "s3"),
    ("elasticsearch", StoreKind::Db, "elasticsearch"),
];

/// The hosts that tell of nothing the system talks to: the machine
/// itself, examples, and where schemas, licences and documents are.
const NOISE: [&str; 30] = [
    "localhost",
    "example.com",
    "example.org",
    "example.net",
    "example.test",
    "example.invalid",
    "w3.org",
    "www.w3.org",
    "json-schema.org",
    "schemas.xmlsoap.org",
    "schema.org",
    "apache.org",
    "www.apache.org",
    "opensource.org",
    "creativecommons.org",
    "mozilla.org",
    "developer.mozilla.org",
    "docs.rs",
    "doc.rust-lang.org",
    "rust-lang.github.io",
    "en.wikipedia.org",
    "stackoverflow.com",
    "datatracker.ietf.org",
    "www.rfc-editor.org",
    "tools.ietf.org",
    "pkg.go.dev",
    "go.dev",
    "golang.org",
    "nodejs.org",
    "tc39.es",
];

/// Whether `name` is what `known` names: the same, a path under it, or
/// what starts as it does before its `*`.
fn names(known: &str, name: &str) -> bool {
    match known.strip_suffix('*') {
        Some(start) => name.starts_with(start),
        None => name
            .strip_prefix(known)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
    }
}

/// What the dependency `name`, or an import of it, says is there, with
/// the name it is known by.
pub(crate) fn dependency(name: &str) -> Option<(&'static str, Known)> {
    let known = DEPENDENCIES.iter().find(|(known, _)| names(known, name));
    known.copied()
}

/// What the infrastructure resources of the type `resource` say is
/// there: a resource may say two things, as a schedule does.
pub(crate) fn resource(resource: &str) -> impl Iterator<Item = Known> {
    let known = RESOURCES.iter();
    known
        .filter(move |(known, _)| names(known, resource))
        .map(|(_, known)| *known)
}

/// The store a compose service of the image `image` is, with its engine.
pub(crate) fn image(image: &str) -> Option<(StoreKind, &'static str)> {
    let name = image.split(':').next().unwrap_or(image);
    let name = name.rsplit('/').next().unwrap_or(name);
    let known = IMAGES.iter().find(|(known, ..)| *known == name);
    known.map(|(_, kind, engine)| (*kind, *engine))
}

/// The hosts whose one-letter names under them are shards of one
/// service, as a map's tiles are served from `a.`, `b.` and `c.`.
const SHARDS: [&str; 6] = [
    "tile.openstreetmap.org",
    "tile.opentopomap.org",
    "basemaps.cartocdn.com",
    "tiles.mapbox.com",
    "global.ssl.fastly.net",
    "tile.thunderforest.com",
];

/// Whether the host `host` tells of nothing the system talks to: an
/// address in numbers, a name kept for examples and tests, one whose
/// last label is no ending a registry has, as a file's or a single
/// letter, a one-letter shard of a host of [`SHARDS`], or one of the
/// hosts known to tell nothing.
pub(crate) fn noise(host: &str) -> bool {
    const FILES: [&str; 6] = ["go", "js", "json", "toml", "ts", "txt"];
    let labels: Vec<&str> = host.split('.').collect();
    let digits = |label: &&str| label.bytes().all(|c| c.is_ascii_digit());
    let last = labels.last().copied().unwrap_or(host);
    let numbers = labels.iter().any(|label| label.is_empty())
        || labels.iter().all(digits)
        || last.starts_with(|c: char| c.is_ascii_digit());
    let kept = ["example", "test", "invalid", "local", "localhost"];
    let shard = host
        .split_once('.')
        .is_some_and(|(first, rest)| first.len() < 2 && SHARDS.contains(&rest));
    numbers
        || shard
        || last.len() < 2
        || kept.contains(&last)
        || FILES.contains(&last)
        || NOISE
            .iter()
            .any(|noise| host == *noise || host.ends_with(&format!(".{noise}")))
}

/// What a program the code starts is to the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Started {
    /// Every program has it under it, or it only moves the system's own
    /// files: by default left out.
    Under,
    /// Another product's, which the system needs at run time: by
    /// default a system outside.
    Needed,
    /// As [`Started::Needed`], with a name no other thing has, so that
    /// the name alone, in code that starts programs, tells of it.
    Named,
}

/// A program Cox knows by name: what it is, in a few words, what it is
/// to a system that starts it, and the id of the system outside it is
/// of, where that is not its own name: the service it is the client
/// of, or what the programs of its kind are together, which a system
/// treats alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tool {
    pub what: &'static str,
    pub started: Started,
    pub of: Option<&'static str>,
}

/// A tool that is by default left out.
const fn under(what: &'static str) -> Tool {
    Tool {
        what,
        started: Started::Under,
        of: None,
    }
}

/// A tool that is by default a system outside.
const fn needed(what: &'static str, started: Started) -> Tool {
    Tool {
        what,
        started,
        of: None,
    }
}

const SHELL: Tool = under("a shell, which every program has under it");
const SYSTEM: Tool = under("a tool of the operating system, which every program has under it");
const OWN_FILES: Tool = under("a tool that only moves the system's own files");
const LANGUAGE_SERVER: Tool = Tool {
    what: "a language server",
    started: Started::Named,
    of: Some("language_server"),
};
const INDEXER: Tool = Tool {
    what: "a SCIP code indexer",
    started: Started::Named,
    of: Some("scip"),
};
const RUNNER: Tool = Tool {
    what: "a runner that fetches a package and starts it",
    started: Started::Named,
    of: Some("package_runner"),
};
const TOOLCHAIN: Tool = needed("a language's build tool", Started::Needed);
const ENGINE: Tool = needed("a container engine", Started::Named);
const MODEL_SERVER: Tool = needed("a server of language models", Started::Named);

/// The programs Cox knows by name, each by its name in small letters,
/// or by what its name starts with before a `*`.
const TOOLS: [(&str, Tool); 76] = [
    ("sh", SHELL),
    ("bash", SHELL),
    ("zsh", SHELL),
    ("env", SHELL),
    ("sudo", SHELL),
    ("ps", SYSTEM),
    ("kill", SYSTEM),
    ("pkill", SYSTEM),
    ("which", SYSTEM),
    ("true", SYSTEM),
    ("false", SYSTEM),
    ("sleep", SYSTEM),
    ("echo", SYSTEM),
    ("uname", SYSTEM),
    ("hostname", SYSTEM),
    ("id", SYSTEM),
    ("whoami", SYSTEM),
    ("date", SYSTEM),
    ("df", SYSTEM),
    ("du", SYSTEM),
    ("lsof", SYSTEM),
    ("launchctl", SYSTEM),
    ("systemctl", SYSTEM),
    ("osascript", SYSTEM),
    ("open", SYSTEM),
    ("xdg-open", SYSTEM),
    ("git", OWN_FILES),
    ("cp", OWN_FILES),
    ("mv", OWN_FILES),
    ("rm", OWN_FILES),
    ("mkdir", OWN_FILES),
    ("ln", OWN_FILES),
    ("cat", OWN_FILES),
    ("ls", OWN_FILES),
    ("find", OWN_FILES),
    ("grep", OWN_FILES),
    ("sed", OWN_FILES),
    ("awk", OWN_FILES),
    ("diff", OWN_FILES),
    ("chmod", OWN_FILES),
    ("chown", OWN_FILES),
    ("touch", OWN_FILES),
    ("tee", OWN_FILES),
    ("head", OWN_FILES),
    ("tail", OWN_FILES),
    ("sort", OWN_FILES),
    ("tar", OWN_FILES),
    ("gzip", OWN_FILES),
    ("gunzip", OWN_FILES),
    ("zip", OWN_FILES),
    ("unzip", OWN_FILES),
    ("rust-analyzer", LANGUAGE_SERVER),
    ("gopls", LANGUAGE_SERVER),
    ("typescript-language-server", LANGUAGE_SERVER),
    ("pyright-langserver", LANGUAGE_SERVER),
    ("clangd", LANGUAGE_SERVER),
    ("scip-*", INDEXER),
    ("quint", needed("the Quint model checker", Started::Named)),
    ("java", needed("the Java runtime", Started::Needed)),
    ("npx", RUNNER),
    ("bunx", RUNNER),
    ("pnpx", RUNNER),
    ("uvx", RUNNER),
    ("docker", ENGINE),
    ("podman", ENGINE),
    (
        "gh",
        Tool {
            what: "GitHub's command-line client",
            started: Started::Needed,
            of: Some("github"),
        },
    ),
    (
        "tailscale",
        needed("the client of a Tailscale network", Started::Named),
    ),
    (
        "adb",
        needed("the bridge to an Android device", Started::Named),
    ),
    ("emulator", needed("the Android emulator", Started::Needed)),
    ("cargo", TOOLCHAIN),
    ("go", TOOLCHAIN),
    ("npm", TOOLCHAIN),
    (
        "govulncheck",
        needed("Go's checker of known vulnerabilities", Started::Named),
    ),
    (
        "ssh",
        needed("the client that reaches another machine", Started::Needed),
    ),
    ("llama-server", MODEL_SERVER),
    ("ollama", MODEL_SERVER),
];

/// What Cox knows of the program named `name`, in small letters.
pub(crate) fn tool(name: &str) -> Option<Tool> {
    let known = TOOLS
        .iter()
        .find(|(known, _)| match known.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => *known == name,
        });
    known.map(|(_, tool)| *tool)
}

/// The name a program is known by, of `said`, what the code names to
/// start it: its last name, in small letters, without the ending of a
/// Windows program. None of what is no one program's name: nothing, a
/// name worked out as it runs, or a file of the repository, named by
/// its place there.
pub(crate) fn program(said: &str) -> Option<String> {
    let own = said.starts_with('.') || (said.contains('/') && !said.starts_with('/'));
    let name = said.rsplit('/').next().unwrap_or(said).to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    let of_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+');
    let named = name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(of_name);
    (named && !own).then(|| name.to_owned())
}

/// The id of the system outside the program named `name` is of: the one
/// [`TOOLS`] says, or its own name as an id.
pub(crate) fn started_of(name: &str) -> String {
    let of = tool(name).and_then(|tool| tool.of);
    of.map_or_else(|| ident(name), str::to_owned)
}

/// `label` as an id: its letters and digits in small letters, what is
/// between them as one `_`.
pub(crate) fn ident(label: &str) -> String {
    let mut id = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('_') {
            id.push('_');
        }
    }
    let id = id.trim_end_matches('_');
    if id.starts_with(|c: char| c.is_ascii_digit()) {
        format!("n{id}")
    } else {
        id.to_owned()
    }
}

/// The hosts of one thing an organisation serves from several domains,
/// each with the id of the system outside it is, the most specific
/// first: a name is that host and every host under it, and one after
/// `*.` only the hosts under it.
const HOSTS: [(&str, &str); 10] = [
    ("fcm.googleapis.com", "web_push"),
    ("updates.push.services.mozilla.com", "web_push"),
    ("web.push.apple.com", "web_push"),
    ("*.notify.windows.com", "web_push"),
    ("*.push.apple.com", "web_push"),
    ("accounts.google.com", "google"),
    ("google.com", "google"),
    ("googleapis.com", "google"),
    ("gstatic.com", "google"),
    ("googleusercontent.com", "google"),
];

/// The id of the system outside the host `host` is of: the one
/// [`HOSTS`] knows it by, or else the label of the domain it is
/// registered as, the one before its public ending: `github` of
/// `api.github.com`, `acme` of `www.acme.co.jp`.
pub(crate) fn domain(host: &str) -> String {
    const SECOND: [&str; 10] = [
        "ac", "co", "com", "edu", "go", "gov", "ne", "net", "or", "org",
    ];
    let under = |name: &str| {
        host.strip_suffix(name)
            .is_some_and(|rest| rest.ends_with('.'))
    };
    let known = HOSTS
        .iter()
        .find(|(name, _)| match name.strip_prefix("*.") {
            Some(name) => under(name),
            None => host == *name || under(name),
        });
    if let Some((_, id)) = known {
        return (*id).to_owned();
    }
    let labels: Vec<&str> = host.split('.').collect();
    let country = labels.last().is_some_and(|last| last.len() == 2);
    let second = labels.len() > 2 && country && SECOND.contains(&labels[labels.len() - 2]);
    let at = labels.len().saturating_sub(if second { 3 } else { 2 });
    ident(labels.get(at).copied().unwrap_or(host))
}
