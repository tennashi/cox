//! What a card of the C4 map says under its name: of a component that
//! says its `runtime`, the technology in words a human reads; of one
//! that only owns files, where they are from the component it is inside
//! of. `ael` takes any string as a `runtime`, and most repositories
//! write an identifier, with where it runs after `on` or `in`: the map
//! says where a card runs by its place, so that end is left out here.

/// How the words of a `runtime` written as an identifier are read, the
/// longest of those that start at a word taken first. A word that is not
/// here is read as it is written.
const READ: &[(&[&str], &str)] = &[
    (&["single", "page", "app"], "SPA"),
    (&["progressive", "web", "app"], "PWA"),
    (&["command", "line", "tool"], "CLI"),
    (&["command", "line"], "CLI"),
    (&["google", "cloud", "storage"], "GCS"),
    (&["cloud", "run"], "Cloud Run"),
    (&["cloud", "sql"], "Cloud SQL"),
    (&["cloud", "storage"], "Cloud Storage"),
    (&["cloud", "tasks"], "Cloud Tasks"),
    (&["file", "system"], "files"),
    (&["filesystem"], "files"),
    (&["api"], "API"),
    (&["bun"], "Bun"),
    (&["cef"], "CEF"),
    (&["chromium"], "Chromium"),
    (&["cli"], "CLI"),
    (&["css"], "CSS"),
    (&["deno"], "Deno"),
    (&["firestore"], "Firestore"),
    (&["gcs"], "GCS"),
    (&["go"], "Go"),
    (&["google"], "Google"),
    (&["gpui"], "GPUI"),
    (&["grpc"], "gRPC"),
    (&["html"], "HTML"),
    (&["http"], "HTTP"),
    (&["ios"], "iOS"),
    (&["java"], "Java"),
    (&["javascript"], "JavaScript"),
    (&["json"], "JSON"),
    (&["kotlin"], "Kotlin"),
    (&["macos"], "macOS"),
    (&["mysql"], "MySQL"),
    (&["node"], "Node.js"),
    (&["openapi"], "OpenAPI"),
    (&["openrc"], "OpenRC"),
    (&["podman"], "Podman"),
    (&["postgres"], "PostgreSQL"),
    (&["postgresql"], "PostgreSQL"),
    (&["prisma"], "Prisma"),
    (&["pwa"], "PWA"),
    (&["python"], "Python"),
    (&["react"], "React"),
    (&["redis"], "Redis"),
    (&["ruby"], "Ruby"),
    (&["rust"], "Rust"),
    (&["s3"], "S3"),
    (&["spa"], "SPA"),
    (&["sql"], "SQL"),
    (&["sqlite"], "SQLite"),
    (&["swift"], "Swift"),
    (&["terraform"], "Terraform"),
    (&["tokio"], "Tokio"),
    (&["typescript"], "TypeScript"),
    (&["websocket"], "WebSocket"),
];

/// The words after which an identifier says where it runs.
const WHERE: [&str; 2] = ["on", "in"];

/// The technology `runtime` says, as a card shows it: an identifier in
/// the words it is read as, without where it runs; anything else, which
/// a human wrote to be read, as it is.
pub(super) fn technology(runtime: &str) -> String {
    let identifier = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    if !runtime.chars().all(identifier) {
        return runtime.trim().to_owned();
    }
    let words: Vec<&str> = runtime.split('_').filter(|word| !word.is_empty()).collect();
    let end = (words.iter().skip(1))
        .position(|word| WHERE.contains(word))
        .map_or(words.len(), |at| at + 1);
    let mut rest = &words[..end];
    let mut read: Vec<String> = Vec::new();
    while let Some(first) = rest.first() {
        let known = (READ.iter())
            .filter(|(words, _)| rest.starts_with(words))
            .max_by_key(|(words, _)| words.len());
        let (taken, word) = known.map_or((1, *first), |(words, read)| (words.len(), *read));
        read.push(word.to_owned());
        rest = &rest[taken..];
    }
    // A word read as it is written starts the line as a sentence does.
    if let Some(first) = read
        .first_mut()
        .filter(|first| !first.contains(char::is_uppercase))
    {
        let (head, tail) = first.split_at(first.chars().next().map_or(0, char::len_utf8));
        *first = head.to_uppercase() + tail;
    }
    read.join(" ")
}

/// The folder or the file a glob is of, where it is of one: without the
/// end that takes everything below it.
pub(super) fn path(glob: &str) -> &str {
    let whole = ["/**/*", "/**", "/*"];
    (whole.iter())
        .find_map(|end| glob.strip_suffix(end))
        .filter(|path| !path.is_empty())
        .unwrap_or(glob)
}

/// The path of `glob` from the deepest of the folders `around` that it
/// is below, or else its whole path.
pub(super) fn within<'g, 'a>(glob: &'g str, around: impl Iterator<Item = &'a str>) -> &'g str {
    let whole = path(glob);
    let below = |folder: &str| whole.strip_prefix(path(folder))?.strip_prefix('/');
    (around.filter_map(below))
        .filter(|rest| !rest.is_empty())
        .min_by_key(|rest| rest.len())
        .unwrap_or(whole)
}
