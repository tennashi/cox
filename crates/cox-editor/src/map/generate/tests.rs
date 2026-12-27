//! The map generated from small indexes, built here as an indexer would
//! write them, each file's text in it.

use std::collections::{BTreeMap, BTreeSet};

use prost::Message;

use super::text::{doc_of, sig_of};
use super::*;
use crate::map::generated::{CallKind, DriftKind, Slice};
use crate::map::vocabulary::Effect;
use crate::scip::{Document, Occurrence, SymbolInformation, kind, role};

/// A file of a project, and what an index says of it.
struct File {
    path: String,
    lines: Vec<String>,
    occurrences: Vec<Occurrence>,
    symbols: Vec<SymbolInformation>,
}

impl File {
    fn new(path: &str, text: &str) -> Self {
        Self {
            path: path.to_owned(),
            lines: text.lines().map(str::to_owned).collect(),
            occurrences: Vec::new(),
            symbols: Vec::new(),
        }
    }

    /// The range of `name` on `line`.
    fn range(&self, line: usize, name: &str) -> Vec<i32> {
        let start = self.lines[line]
            .find(name)
            .unwrap_or_else(|| panic!("no `{name}` on line {line} of {}", self.path));
        let line = i32::try_from(line).unwrap();
        let start = i32::try_from(start).unwrap();
        vec![line, start, start + i32::try_from(name.len()).unwrap()]
    }

    /// Defines `symbol`, a `kind`, named `name` on `line`, its definition
    /// spanning the lines `spans`.
    fn define(&mut self, symbol: &str, kind: i32, line: usize, name: &str, spans: (usize, usize)) {
        let (start, end) = (
            i32::try_from(spans.0).unwrap(),
            i32::try_from(spans.1).unwrap(),
        );
        self.occurrences.push(Occurrence {
            range: self.range(line, name),
            symbol: symbol.to_owned(),
            symbol_roles: role::DEFINITION,
            enclosing_range: vec![start, 0, end, 1],
            ..Occurrence::default()
        });
        self.symbols.push(SymbolInformation {
            symbol: symbol.to_owned(),
            kind,
            documentation: vec![format!("The {name}. More of it.")],
            ..SymbolInformation::default()
        });
    }

    fn refer(&mut self, symbol: &str, line: usize, name: &str) {
        self.refer_as(symbol, line, name, 0);
    }

    /// Names `symbol` on `line`, in the [`role`]s `roles`.
    fn refer_as(&mut self, symbol: &str, line: usize, name: &str, roles: i32) {
        self.occurrences.push(Occurrence {
            range: self.range(line, name),
            symbol: symbol.to_owned(),
            symbol_roles: roles,
            ..Occurrence::default()
        });
    }

    fn text(&self) -> String {
        self.lines.join("\n")
    }
}

/// The index of `files`, each with its text.
fn index(files: &[File]) -> Index {
    let documents = files
        .iter()
        .map(|file| Document {
            relative_path: file.path.clone(),
            occurrences: file.occurrences.clone(),
            symbols: file.symbols.clone(),
            text: file.text(),
            position_encoding: 1,
            ..Document::default()
        })
        .collect();
    Index { documents }
}

/// A symbol of the Rust package `app`, as rust-analyzer writes it.
fn rust(path: &str) -> String {
    format!("rust-analyzer cargo app 0.1.0 {path}")
}

/// A small app: a server, which keeps a store and calls a helper; the
/// store; a module of the server's methods alone; and the helper, which
/// no box owns.
fn app() -> Index {
    let mut server = File::new(
        "src/server.rs",
        "use crate::store::Store;\n\
         /// Serves.\n\
         pub struct Server {\n    \
             store: Store,\n    \
             count: usize,\n\
         }\n\
         impl Server {\n    \
             pub fn run(&mut self) {\n        \
                 self.store.put(1);\n        \
                 self.count = 2;\n",
    );
    for _ in 0..20 {
        server.lines.push("        helper();".to_owned());
    }
    server.lines.extend(["    }".to_owned(), "}".to_owned()]);
    let end = server.lines.len() - 1;
    server.refer(&rust("store/Store#"), 0, "Store");
    server.define(&rust("server/Server#"), kind::STRUCT, 2, "Server", (1, 5));
    server.define(
        &rust("server/Server#store."),
        kind::FIELD,
        3,
        "store",
        (3, 3),
    );
    server.refer(&rust("store/Store#"), 3, "Store");
    server.define(
        &rust("server/Server#count."),
        kind::FIELD,
        4,
        "count",
        (4, 4),
    );
    server.define(
        &rust("server/impl#[Server]run()."),
        kind::METHOD,
        7,
        "run",
        (7, end - 1),
    );
    server.refer(&rust("server/Server#store."), 8, "store");
    server.refer(&rust("store/impl#[Store]put()."), 8, "put");
    server.refer(&rust("server/Server#count."), 9, "count");
    for line in 10..30 {
        server.refer(&rust("util/helper()."), line, "helper");
    }

    let mut store = File::new(
        "src/store.rs",
        "/// Keeps.\n\
         pub struct Store {\n    \
             items: Vec<u32>,\n\
         }\n\
         impl Store {\n    \
             pub fn put(&mut self, item: u32) {\n        \
                 self.items.push(item);\n    \
             }\n\
         }",
    );
    store.define(&rust("store/Store#"), kind::STRUCT, 1, "Store", (0, 3));
    store.define(&rust("store/Store#items."), kind::FIELD, 2, "items", (2, 2));
    store.define(
        &rust("store/impl#[Store]put()."),
        kind::METHOD,
        5,
        "put",
        (5, 7),
    );
    store.refer(&rust("store/Store#items."), 6, "items");

    let mut glue = File::new(
        "src/server/glue.rs",
        "impl Server {\n    pub fn extra(&self) {}\n}",
    );
    glue.define(
        &rust("server/glue/impl#[Server]extra()."),
        kind::METHOD,
        1,
        "extra",
        (1, 1),
    );

    let mut util = File::new("src/util.rs", "pub fn helper() {}");
    util.define(&rust("util/helper()."), kind::FUNCTION, 0, "helper", (0, 0));

    index(&[server, store, glue, util])
}

const APP: &str = r#"{
  "says": "A small app",
  "nodes": {
    "app": { "name": "App" },
    "user": { "name": "User", "icon": "person", "kind": "outside" },
    "server": { "name": "Server", "claims": ["app/server"] },
    "store": { "name": "Store", "claims": ["app/store"] },
    "glue": { "name": "Glue", "claims": ["app/server/glue"] },
    "gone": { "name": "Gone", "claims": ["app/gone"] }
  },
  "top": { "center": "app", "left": ["user"], "lines": [{ "from": "user", "to": "app" }] },
  "levels": {
    "app": {
      "box": [-400, -260, 800, 520],
      "outer": { "user": ["left", 0] },
      "parts": { "server": [-350, -200], "store": [100, -200], "glue": [-350, 100], "gone": [100, 100] },
      "lines": [{ "from": "user", "to": "server", "both": true }]
    }
  },
  "agreed": [
    { "id": "unowned:app/util", "why": "Helpers every box uses." },
    { "id": "claim-gone:app/old", "why": "Renamed." }
  ]
}"#;

/// [`app`], as the vocabulary of a map told by hand is: each box owns
/// files, the glue those of a folder, and one a file the index does not
/// have; and every line is a person's.
const APP_BY_HAND: &str = r#"{
  "nodes": {
    "app": { "name": "App", "lines": "hand" },
    "user": { "name": "User", "kind": "outside", "lines": "hand" },
    "server": { "name": "Server", "lines": "hand", "files": ["src/server.rs"] },
    "store": { "name": "Store", "lines": "hand", "files": ["src/store.rs"] },
    "glue": { "name": "Glue", "lines": "hand", "files": ["src/server"] },
    "gone": { "name": "Gone", "lines": "hand", "files": ["src/gone.rs"] }
  },
  "top": { "center": "app", "left": ["user"], "lines": [{ "from": "user", "to": "app" }] },
  "levels": {
    "app": {
      "box": [-400, -260, 800, 520],
      "outer": { "user": ["left", 0] },
      "parts": { "server": [-350, -200], "store": [100, -200], "glue": [-350, 100], "gone": [100, 100] },
      "lines": [{ "from": "user", "to": "server", "both": true }]
    }
  }
}"#;

fn generated(vocabulary: &str, index: &Index) -> Generated {
    generate(
        index,
        &Vocabulary::parse(vocabulary).unwrap(),
        "",
        &[],
        &BTreeMap::new(),
    )
}

fn drift_ids(map: &Generated) -> Vec<&str> {
    map.drift.iter().map(|drift| drift.id.as_str()).collect()
}

#[test]
fn a_library_target_rust_analyzer_names_is_no_module_another_is() {
    let vocabulary = r#"{ "nodes": { "app": { "name": "App", "lines": "hand" },
                                     "all": { "name": "All", "lines": "hand", "files": ["src"] } },
                          "top": { "center": "app" },
                          "levels": { "app": { "box": [0, 0, 400, 300], "parts": { "all": [0, 0] } } } }"#;
    let types = |symbols: &[&str]| -> Vec<String> {
        let mut file = File::new("src/lib.rs", "pub struct Thing;\n");
        for symbol in symbols {
            file.define(&rust(symbol), kind::STRUCT, 0, "Thing", (0, 0));
        }
        // A function of an `extern` block, which no release names a
        // target of.
        file.define(&rust("dlopen()."), kind::FUNCTION, 0, "Thing", (0, 0));
        generated(vocabulary, &index(&[file]))
            .types
            .into_keys()
            .collect()
    };
    // A newer release names every module's target first: the library's
    // is no module, and two binaries' modules stay apart.
    assert_eq!(
        types(&[
            "lib/Thing#",
            "lib/store/Thing#",
            "bin/a/foo/Thing#",
            "bin/b/foo/Thing#"
        ]),
        [
            "app/Thing",
            "app/bin/a/foo/Thing",
            "app/bin/b/foo/Thing",
            "app/store/Thing"
        ]
    );
    // An older release names none, and names the crate's top `crate`,
    // so its module `lib` is one.
    assert_eq!(
        types(&["crate/", "Thing#", "lib/store/Thing#"]),
        ["app/Thing", "app/lib/store/Thing"]
    );
}

#[test]
fn each_box_owns_the_types_of_the_files_it_claims() {
    let map = generated(APP_BY_HAND, &app());
    let server = &map.types["app/server/Server"];
    assert_eq!(server.owner, "server");
    assert_eq!(server.kind, "struct");
    assert_eq!((server.file.as_str(), server.line), ("src/server.rs", 3));
    assert_eq!(server.doc, "The Server.");
    let fields: Vec<&str> = server
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(fields, ["store", "count"]);
    // The methods of another file's `impl Server` are still the
    // server's, though its file is the glue's.
    let functions: Vec<&str> = server
        .functions
        .iter()
        .map(|function| function.key.as_str())
        .collect();
    assert_eq!(
        functions,
        ["app/server/Server::run", "app/server/Server::extra"]
    );
    assert_eq!(map.types["app/store/Store"].owner, "store");
    assert_eq!(map.types.len(), 2);
    // A field's type names the box that owns it.
    assert_eq!(server.fields[0].to, ["store"]);
    assert_eq!(map.nodes["app/server/Server"].kind, NodeKind::Type);
    assert_eq!(
        map.nodes["app/server/Server"].code.as_deref(),
        Some("struct")
    );
}

#[test]
fn each_file_a_box_owns_names_the_box() {
    let map = generated(APP, &app());
    let files: Vec<(&str, &str)> = map
        .files
        .iter()
        .map(|(file, owner)| (file.as_str(), owner.as_str()))
        .collect();
    // The helper's file no box owns.
    assert_eq!(
        files,
        [
            ("src/server.rs", "server"),
            ("src/server/glue.rs", "glue"),
            ("src/store.rs", "store"),
        ]
    );
}

#[test]
fn uses_and_calls_tell_where_a_member_is_named_and_written() {
    let map = generated(APP_BY_HAND, &app());
    let server = &map.types["app/server/Server"];
    let put = &map.types["app/store/Store"].functions[0];
    assert_eq!(put.uses.len(), 1);
    assert_eq!(put.uses[0].within, "Server::run");
    assert_eq!(
        put.uses[0].function.as_deref(),
        Some("app/server/Server::run")
    );
    assert_eq!(put.uses[0].node.as_deref(), Some("app/server/Server"));
    assert!(server.fields[1].uses[0].writes);
    assert!(!server.fields[0].uses[0].writes);
    assert!(map.types["app/store/Store"].fields[0].uses[0].writes);
    // The store named in the server's field is a use in its declaration;
    // the one imported above it is none.
    let store_uses = &map.types["app/store/Store"].uses;
    assert_eq!(store_uses.len(), 1);
    assert_eq!(store_uses[0].within, "Server.store");
    assert!(store_uses[0].declaration);
    assert_eq!(store_uses[0].node.as_deref(), Some("server"));

    let calls: Vec<(&str, CallKind, Option<&str>, usize, bool)> = server.functions[0]
        .calls
        .iter()
        .map(|call| {
            (
                call.name.as_str(),
                call.kind,
                call.node.as_deref(),
                call.count,
                call.writes,
            )
        })
        .collect();
    assert_eq!(
        calls,
        [
            (
                "Server.store",
                CallKind::Field,
                Some("app/server/Server"),
                1,
                false
            ),
            (
                "Store::put",
                CallKind::Function,
                Some("app/store/Store"),
                1,
                false
            ),
            (
                "Server.count",
                CallKind::Field,
                Some("app/server/Server"),
                1,
                true
            ),
            ("util::helper", CallKind::Function, None, 20, false),
        ]
    );
}

#[test]
fn the_lines_inside_a_box_come_from_where_its_types_meet_the_boxes_around() {
    let map = generated(APP_BY_HAND, &app());
    // Inside each box, a line from the type that names the other box, and
    // to the type the other box uses; the user's line, which no code
    // backs, goes on to the server's edge.
    let inside = |owner: &str| -> Vec<(String, String)> {
        map.levels[owner]
            .lines
            .iter()
            .map(|line| (line.from.clone(), line.to.clone()))
            .collect()
    };
    assert_eq!(
        inside("server"),
        [
            ("app/server/Server".to_owned(), "store".to_owned()),
            ("user".to_owned(), "server".to_owned())
        ]
    );
    assert_eq!(
        inside("store"),
        [("server".to_owned(), "app/store/Store".to_owned())]
    );
    assert!(map.levels["server"].parts.contains_key("app/server/Server"));
    assert!(!map.levels.contains_key("glue"));
}

#[test]
fn the_drift_is_where_the_vocabulary_and_the_code_disagree() {
    let map = generated(APP, &app());
    assert_eq!(
        drift_ids(&map),
        [
            "claim-gone:app/gone",
            "no-types:glue",
            "unowned:app/util",
            "agreed-stale:claim-gone:app/old",
        ]
    );
    let kinds: Vec<DriftKind> = map.drift.iter().map(|drift| drift.kind).collect();
    assert_eq!(
        kinds,
        [
            DriftKind::ClaimGone,
            DriftKind::NoTypes,
            DriftKind::Unowned,
            DriftKind::AgreedStale
        ]
    );
    assert_eq!(map.drift[0].nodes, ["gone"]);
    assert_eq!(
        map.drift[1].text,
        "Glue owns no types of its own, only functions of Server"
    );
    assert_eq!(map.drift[2].nodes, ["server"]);
    assert_eq!(map.drift[2].count, Some(20));
    assert_eq!(
        map.drift[2].agreed.as_deref(),
        Some("Helpers every box uses.")
    );
    assert_eq!(map.drift[3].agreed, None);
}

#[test]
fn code_that_meets_where_no_level_shows_both_boxes_is_drift() {
    let vocabulary = APP.replace(r#", "store": [100, -200]"#, "");
    let map = generated(&vocabulary, &app());
    let undrawn = map
        .drift
        .iter()
        .find(|drift| drift.kind == DriftKind::Undrawn)
        .unwrap();
    assert_eq!(undrawn.id, "undrawn:server|store");
    assert_eq!(undrawn.count, Some(2));
    let sites: Vec<(&str, usize, &str)> = undrawn
        .at
        .iter()
        .map(|site| (site.file.as_str(), site.line, site.within.as_str()))
        .collect();
    assert_eq!(
        sites,
        [
            ("src/server.rs", 9, "Server::run"),
            ("src/server.rs", 4, "")
        ]
    );
    // A box with no place has no level of its types, though it has them.
    assert!(!map.levels.contains_key("store"));
    assert!(map.types.contains_key("app/store/Store"));
}

/// [`app`]'s server, and its store in a box of its own, `group`, which
/// keeps its lines as `lines` says, and holds a line as `line` writes it;
/// the group's level shows the server around it, as `at` writes it.
fn grouped(lines: &str, line: &str, at: &str) -> String {
    format!(
        r#"{{
          "nodes": {{
            "app": {{ "name": "App" }},
            "server": {{ "name": "Server", "claims": ["app/server"] }},
            "group": {{ "name": "Group", "lines": "{lines}" }},
            "store": {{ "name": "Store", "claims": ["app/store"] }}
          }},
          "top": {{ "center": "app" }},
          "levels": {{
            "app": {{
              "box": [0, 0, 800, 500],
              "parts": {{ "server": [0, 0], "group": [300, 0] }},
              "lines": [{line}]
            }},
            "group": {{
              "box": [0, 0, 800, 500],
              "at": {{ {at} }},
              "parts": {{ "store": [300, 0] }}
            }}
          }},
          "agreed": [{{ "id": "unowned:app/util", "why": "Helpers." }}]
        }}"#
    )
}

const SERVER_AT: &str = r#""server": [0, 0]"#;

/// The drift of `map` not agreed on.
fn open_drift(map: &Generated) -> Vec<&str> {
    map.drift
        .iter()
        .filter(|drift| drift.agreed.is_none())
        .map(|drift| drift.id.as_str())
        .collect()
}

fn line_ends(map: &Generated, level: &str) -> Vec<(String, String, bool)> {
    map.levels[level]
        .lines
        .iter()
        .map(|line| (line.from.clone(), line.to.clone(), line.weak))
        .collect()
}

#[test]
fn a_box_drawn_closed_stands_for_the_boxes_inside_it() {
    let map = generated(&grouped("generated", "", SERVER_AT), &app());
    let line = |from: &str, to: &str| (from.to_owned(), to.to_owned(), false);
    // Where the group is closed, its line is the store's, as often.
    assert_eq!(line_ends(&map, "app"), [line("server", "group")]);
    assert_eq!(line_ends(&map, "group"), [line("server", "store")]);
    let edges: Vec<(&str, &str, usize)> = map
        .edges
        .iter()
        .map(|edge| (edge.a.as_str(), edge.b.as_str(), edge.count))
        .collect();
    assert_eq!(edges, [("group", "server", 2), ("server", "store", 2)]);
    // Inside the server, the field that names the store names the group.
    assert_eq!(
        line_ends(&map, "server"),
        [line("app/server/Server", "group")]
    );
    assert!(map.levels["store"].parts.contains_key("app/store/Store"));
    assert_eq!(open_drift(&map), Vec::<&str>::new());
}

#[test]
fn a_box_that_keeps_its_lines_by_hand_keeps_those_of_the_boxes_inside_it() {
    // Inside the group, where the server is around, the code gives the
    // line; where the group is closed, a person does.
    let map = generated(&grouped("hand", "", SERVER_AT), &app());
    assert_eq!(map.levels["app"].lines, []);
    assert_eq!(line_ends(&map, "group")[0].1, "store");
    assert_eq!(open_drift(&map), Vec::<&str>::new());
    // Where the group's level places none around it, the map places the
    // server there, and the code gives the line all the same.
    let map = generated(&grouped("hand", "", ""), &app());
    assert_eq!(line_ends(&map, "group")[0].1, "store");
    assert_eq!(open_drift(&map), Vec::<&str>::new());
    let map = generated(
        &grouped("hand", r#"{ "from": "server", "to": "group" }"#, ""),
        &app(),
    );
    assert_eq!(map.levels["app"].lines.len(), 1);
    assert_eq!(open_drift(&map), Vec::<&str>::new());
}

/// The ends of the lines of `map`'s levels that a person placed which
/// the level shows nowhere, as its level and the end: the page has
/// nowhere to draw such a line to.
fn ends_nowhere(map: &Generated) -> Vec<(&str, &str)> {
    let mut nowhere = Vec::new();
    for (opened, level) in map.levels.iter().filter(|(_, level)| level.area.is_some()) {
        for end in level.lines.iter().flat_map(|line| [&line.from, &line.to]) {
            if end != opened
                && !level.parts.contains_key(end)
                && !level.at.contains_key(end)
                && !level.outer.contains_key(end)
                && !level.frames.contains_key(end)
            {
                nowhere.push((opened.as_str(), end.as_str()));
            }
        }
    }
    nowhere
}

#[test]
fn a_level_shows_around_its_box_what_its_lines_reach_that_no_one_placed() {
    let project = app();
    // The group's level places none around it: the code's line from the
    // server, beside the group in the level above, still goes to the
    // store, and the server sits left of the group's box, as it does of
    // the group there.
    let map = generated(&grouped("generated", "", ""), &project);
    let level = &map.levels["group"];
    assert_eq!(line_ways(&map, "group"), [("server", "store", false)]);
    let [x, y] = level.at["server"];
    assert!(x + 216 <= 0, "{x}");
    assert!((0..500).contains(&y), "{y}");
    // Inside the store, its type's line goes on to the server.
    assert_eq!(
        line_ways(&map, "store"),
        [("server", "app/store/Store", false)]
    );
    assert_eq!(ends_nowhere(&map), []);

    // So does an end of a line a person drew: the admin, on the left of
    // the top, sits left of the box, clear of the server.
    let to_store = r#"{ "from": "admin", "to": "store" }"#;
    let map = generated(&people("", "", to_store), &project);
    let level = &map.levels["group"];
    let (admin, server) = (level.at["admin"], level.at["server"]);
    assert!(admin[0] + 248 <= 0, "{admin:?}");
    assert!((admin[1] - server[1]).abs() >= 60, "{admin:?} {server:?}");
    assert_eq!(ends_nowhere(&map), []);

    // Where a person places the server, they say what the level shows
    // around it: the code's lines go to the server alone, and the admin,
    // which their line still reaches, sits past where they placed it.
    let map = generated(&people("", r#""server": [-300, 0]"#, to_store), &project);
    let level = &map.levels["group"];
    assert_eq!(level.at["server"], [-300, 0]);
    assert!(level.at["admin"][0] + 248 <= -300, "{:?}", level.at);
    assert_eq!(ends_nowhere(&map), []);
}

#[test]
fn a_level_that_places_nothing_around_its_box_opens_where_the_box_sits_above() {
    // The server's name is longer than its card: the card is as wide as
    // any, and the page fits the name to it.
    let vocabulary =
        people("", "", "").replace(r#""Server""#, r#""The server that answers everyone""#);
    let map = generated(&vocabulary, &app());
    let level = &map.levels["group"];
    // The group's box grows from the middle of its card, at [300, 0] in
    // the level above, by 292 to each side and 222 up and down: the level
    // above stays around it, its box's edge grown as much, the server and
    // the people left of the card further left, the admin, below it,
    // further down; the admin, though no line of the group reaches it.
    assert_eq!(level.area, Some([0, 0, 800, 500]));
    assert_eq!(level.parts["store"], [300, 0]);
    assert_eq!(level.frames["app"], [-300, 0, 1384, 944]);
    assert_eq!(level.at["server"], [-300, 222]);
    assert_eq!(level.at["user"], [-698, 222]);
    assert_eq!(level.at["admin"], [-698, 644]);
    assert!(!level.at.contains_key("group"));
    assert_eq!(ends_nowhere(&map), []);
    assert_eq!(open_drift(&map), Vec::<&str>::new());
}

/// [`app`]'s server, and its store in a box of its own, `group`, which
/// keeps its lines by hand, among a user and an admin: the user's line
/// goes to the server; the admin's to the app, and on as `admin` writes
/// it; the group's level shows those around it that `at` places, and the
/// lines `lines` writes.
fn people(admin: &str, at: &str, lines: &str) -> String {
    format!(
        r#"{{
          "nodes": {{
            "app": {{ "name": "App" }},
            "user": {{ "name": "User", "kind": "outside" }},
            "admin": {{ "name": "Admin", "kind": "outside" }},
            "server": {{ "name": "Server", "claims": ["app/server"] }},
            "group": {{ "name": "Group", "lines": "hand" }},
            "store": {{ "name": "Store", "claims": ["app/store"] }}
          }},
          "top": {{
            "center": "app",
            "left": ["user", "admin"],
            "lines": [{{ "from": "user", "to": "app", "both": true }}, {{ "from": "admin", "to": "app" }}]
          }},
          "levels": {{
            "app": {{
              "box": [0, 0, 800, 500],
              "outer": {{ "user": ["left", 0], "admin": ["left", 200] }},
              "parts": {{ "server": [0, 0], "group": [300, 0] }},
              "lines": [{{ "from": "user", "to": "server", "both": true }}{admin}]
            }},
            "group": {{
              "box": [0, 0, 800, 500],
              "at": {{ {at} }},
              "parts": {{ "store": [300, 0] }},
              "lines": [{lines}]
            }}
          }},
          "agreed": [{{ "id": "unowned:app/util", "why": "Helpers." }}]
        }}"#
    )
}

/// The lines of `level`, as `from`, `to` and whether both ways.
fn line_ways<'m>(map: &'m Generated, level: &str) -> Vec<(&'m str, &'m str, bool)> {
    map.levels[level]
        .lines
        .iter()
        .map(|line| (line.from.as_str(), line.to.as_str(), line.both))
        .collect()
}

/// [`app`]'s server, and its store in a box of its own, `group`, among
/// a user, an admin and a mail service, every line a person's: the
/// user's goes to the server, which mails what cannot be taken back; the
/// admin's to the group. The group's level shows beside it what `outer`
/// writes, and has the lines `lines` writes.
fn people_by_hand(outer: &str, lines: &str) -> String {
    format!(
        r#"{{
          "nodes": {{
            "app": {{ "name": "App", "lines": "hand" }},
            "user": {{ "name": "User", "kind": "outside", "lines": "hand" }},
            "admin": {{ "name": "Admin", "kind": "outside", "lines": "hand" }},
            "mail": {{ "name": "Mail", "kind": "outside", "lines": "hand" }},
            "server": {{ "name": "Server", "lines": "hand", "files": ["src/server.rs"] }},
            "group": {{ "name": "Group", "lines": "hand" }},
            "store": {{ "name": "Store", "lines": "hand", "files": ["src/store.rs"] }}
          }},
          "top": {{
            "center": "app",
            "left": ["user", "admin"],
            "right": ["mail"],
            "lines": [{{ "from": "user", "to": "app", "both": true }}, {{ "from": "admin", "to": "app" }},
                      {{ "from": "app", "to": "mail", "effect": "irreversible" }}]
          }},
          "levels": {{
            "app": {{
              "box": [0, 0, 800, 500],
              "outer": {{ "user": ["left", 0], "admin": ["left", 200], "mail": ["right", 0] }},
              "parts": {{ "server": [0, 0], "group": [300, 0] }},
              "lines": [{{ "from": "user", "to": "server", "both": true }},
                        {{ "from": "admin", "to": "group" }},
                        {{ "from": "server", "to": "mail", "effect": "irreversible" }}]
            }},
            "group": {{
              "box": [0, 0, 800, 500],
              "outer": {{ {outer} }},
              "parts": {{ "store": [300, 0] }},
              "lines": [{lines}]
            }}
          }}
        }}"#
    )
}

#[test]
fn a_box_opened_keeps_the_lines_a_person_drew_to_it() {
    let project = app();
    let map = generated(&people_by_hand("", ""), &project);
    // The server opens on its types, which no code ties to the user or
    // to the mail: their lines go to its edge, as they were drawn, both
    // ways or with what cannot be taken back. Its type names the store,
    // which the level the server is in does not show: no line tells it.
    assert_eq!(
        line_ways(&map, "server"),
        [("user", "server", true), ("server", "mail", false)]
    );
    let effects: Vec<Option<Effect>> = map.levels["server"]
        .lines
        .iter()
        .map(|line| line.effect)
        .collect();
    assert_eq!(effects, [None, Some(Effect::Irreversible)]);
    // The group's level places nothing around its box, so the level above
    // stays around it: the store's type has the code's line from the
    // server there, and keeps none, as the group's level has none to the
    // store.
    assert_eq!(
        line_ways(&map, "store"),
        [("server", "app/store/Store", false)]
    );

    // A level that tells what is beside its box, as what its lines reach
    // there, shows that alone around it: the admin's line, drawn on to
    // the store, goes on to the store's edge as the store opens, and the
    // server, which that level does not show, has no line to its type.
    let map = generated(
        &people_by_hand(
            r#""admin": ["left", 0]"#,
            r#"{ "from": "admin", "to": "store" }"#,
        ),
        &project,
    );
    assert_eq!(line_ways(&map, "store"), [("admin", "store", false)]);
}

#[test]
fn a_box_opened_keeps_the_lines_of_its_code_its_types_do_not_draw() {
    // `a`'s free function calls `b`'s, which neither box's types do.
    let mut a = File::new("src/a.rs", "pub struct A {}\npub fn go() {\n    b::f();\n}");
    a.define(&rust("a/A#"), kind::STRUCT, 0, "A", (0, 0));
    a.define(&rust("a/go()."), kind::FUNCTION, 1, "go", (1, 3));
    a.refer(&rust("b/f()."), 2, "f");
    let mut b = File::new("src/b.rs", "pub struct B {}\npub fn f() {}");
    b.define(&rust("b/B#"), kind::STRUCT, 0, "B", (0, 0));
    b.define(&rust("b/f()."), kind::FUNCTION, 1, "f", (1, 1));
    let vocabulary = r#"{
      "nodes": { "app": { "name": "App" },
                 "a": { "name": "A", "claims": ["app/a"] },
                 "b": { "name": "B", "claims": ["app/b"] } },
      "top": { "center": "app" },
      "levels": { "app": { "box": [0, 0, 800, 500], "parts": { "a": [0, 0], "b": [300, 0] } } }
    }"#;
    let map = generated(vocabulary, &index(&[a, b]));
    assert_eq!(line_ways(&map, "app"), [("a", "b", false)]);
    // Inside either, the line goes to the edge of the box opened.
    assert_eq!(line_ways(&map, "a"), [("a", "b", false)]);
    assert_eq!(line_ways(&map, "b"), [("a", "b", false)]);
}

#[test]
fn a_box_that_stays_closed_shows_no_types_but_keeps_its_lines() {
    let vocabulary = APP.replace(
        r#""claims": ["app/store"] }"#,
        r#""claims": ["app/store"], "open": false }"#,
    );
    let map = generated(&vocabulary, &app());
    assert!(!map.types.contains_key("app/store/Store"));
    assert!(!map.levels.contains_key("store"));
    assert_eq!(map.edges[0].count, 2);
    assert_eq!(map.types["app/server/Server"].fields[0].to, ["store"]);
}

#[test]
fn the_same_index_and_vocabulary_give_the_same_bytes() {
    let project = app();
    let first = serde_json::to_vec(&generated(APP_BY_HAND, &project)).unwrap();
    assert_eq!(
        serde_json::to_vec(&generated(APP_BY_HAND, &project)).unwrap(),
        first
    );
    // Nor does the order the indexer wrote its files in matter.
    let mut index = app();
    index.documents.reverse();
    assert_eq!(
        serde_json::to_vec(&generated(APP_BY_HAND, &index)).unwrap(),
        first
    );
}

#[test]
fn the_outline_is_the_map_without_its_types_details() {
    let map = generated(APP_BY_HAND, &app());
    let mut whole = serde_json::to_value(&map).unwrap();
    for ty in whole["types"].as_object_mut().unwrap().values_mut() {
        for detail in ["doc", "fields", "functions", "uses"] {
            assert!(ty.as_object_mut().unwrap().remove(detail).is_some());
        }
    }
    assert_eq!(serde_json::to_value(map.outline()).unwrap(), whole);
    let driven = generated(DRIVEN_BY_HAND, &driven());
    assert!(serde_json::to_value(driven.outline()).unwrap()["slices"].is_array());
}

#[test]
fn a_types_detail_is_the_type_and_what_the_other_types_fields_it_uses_name() {
    let mut server = File::new(
        "src/server.rs",
        "pub struct Server {\n    \
             store: Store,\n\
         }\n\
         impl Server {\n    \
             pub fn run(&self) {\n        \
                 self.store.inner;\n    \
             }\n\
         }",
    );
    server.define(&rust("server/Server#"), kind::STRUCT, 0, "Server", (0, 2));
    server.define(
        &rust("server/Server#store."),
        kind::FIELD,
        1,
        "store",
        (1, 1),
    );
    server.refer(&rust("store/Store#"), 1, "Store");
    server.define(
        &rust("server/impl#[Server]run()."),
        kind::METHOD,
        4,
        "run",
        (4, 6),
    );
    server.refer(&rust("server/Server#store."), 5, "store");
    server.refer(&rust("store/Store#inner."), 5, "inner");
    let mut store = File::new(
        "src/store.rs",
        "pub struct Store {\n    inner: Inner,\n}\npub struct Inner {}",
    );
    store.define(&rust("store/Store#"), kind::STRUCT, 0, "Store", (0, 2));
    store.define(&rust("store/Store#inner."), kind::FIELD, 1, "inner", (1, 1));
    store.refer(&rust("store/Inner#"), 1, "Inner");
    store.define(&rust("store/Inner#"), kind::STRUCT, 3, "Inner", (3, 3));
    let map = generated(APP_BY_HAND, &index(&[server, store]));

    let detail = map.detail("app/server/Server").unwrap();
    assert_eq!(detail.ty, &map.types["app/server/Server"]);
    // Its own field tells what it names itself.
    let named: Vec<(&str, &[String])> = detail.to.into_iter().collect();
    assert_eq!(
        named,
        [("app/store/Store.inner", &["app/store/Inner".to_owned()][..])]
    );
    assert!(map.detail("app/store/Store").unwrap().to.is_empty());
    assert_eq!(map.detail("app/server/Nothing"), None);
}

/// Boxes `a` to `d`, each a module with a function that calls the
/// others' as often as `calls` says, from the first to the second.
fn meeting(calls: &[(&str, &str, usize)]) -> Index {
    let files = ["a", "b", "c", "d", "x", "y", "z"].map(|module| {
        let mut file = File::new(&format!("src/{module}.rs"), "pub fn f() {");
        let mut called = Vec::new();
        for &(from, to, count) in calls.iter().filter(|(from, _, _)| *from == module) {
            for _ in 0..count {
                file.lines.push(format!("    {to}::f();"));
                called.push((file.lines.len() - 1, to, from));
            }
        }
        file.lines.push("}".to_owned());
        let end = file.lines.len() - 1;
        file.define(
            &rust(&format!("{module}/f().")),
            kind::FUNCTION,
            0,
            "f",
            (0, end),
        );
        for (line, to, _) in called {
            file.refer(&rust(&format!("{to}/f().")), line, "f");
        }
        file
    });
    index(&files)
}

/// A vocabulary of the boxes of [`meeting`], those in `parts` placed in
/// a level, and those in `at` around it.
fn boxes(parts: &str, at: &str) -> String {
    let nodes: Vec<String> = ["a", "b", "c", "d", "x", "y", "z"]
        .iter()
        .map(|id| format!(r#""{id}": {{ "name": "{id}", "claims": ["app/{id}"] }}"#))
        .collect();
    format!(
        r#"{{ "nodes": {{ "app": {{ "name": "App" }}, {} }},
             "top": {{ "center": "app" }},
             "levels": {{ "app": {{ "box": [0, 0, 1000, 600], "at": {{ {at} }}, "parts": {{ {parts} }} }} }} }}"#,
        nodes.join(", ")
    )
}

#[test]
fn a_box_keeps_its_two_heaviest_lines_and_the_rest_are_weak() {
    let project = meeting(&[
        ("a", "b", 5),
        ("b", "a", 2),
        ("a", "c", 4),
        ("b", "c", 3),
        ("b", "d", 2),
        ("a", "d", 1),
        ("c", "d", 1),
    ]);
    let vocabulary = boxes(
        r#""a": [0, 0], "b": [300, 0], "c": [0, 200], "d": [300, 200]"#,
        "",
    );
    let map = generated(&vocabulary, &project);
    let lines: Vec<(&str, &str, bool, bool)> = map.levels["app"]
        .lines
        .iter()
        .map(|line| (line.from.as_str(), line.to.as_str(), line.both, line.weak))
        .collect();
    assert_eq!(
        lines,
        [
            ("a", "b", true, false),
            ("a", "c", false, false),
            ("a", "d", false, false),
            ("b", "c", false, false),
            ("b", "d", false, false),
            ("c", "d", false, true),
        ]
    );
}

#[test]
fn boxes_swap_places_only_to_shorten_their_lines() {
    let project = meeting(&[("x", "y", 10)]);
    let around = r#""x": [0, 0]"#;
    let map = generated(&boxes(r#""z": [300, 0], "y": [600, 0]"#, around), &project);
    let parts = &map.levels["app"].parts;
    assert_eq!((parts["y"], parts["z"]), ([300, 0], [600, 0]));
    assert_eq!(map.levels["app"].lines[0].from, "x");
    let map = generated(&boxes(r#""y": [300, 0], "z": [600, 0]"#, around), &project);
    let parts = &map.levels["app"].parts;
    assert_eq!((parts["y"], parts["z"]), ([300, 0], [600, 0]));
}

/// A package of Go, `example.com/m/pkg`, whose files are in `pkg` in
/// the folder `within` of the index's, with a `/` after it, or empty: in
/// `a.go`, a type that names the type of `b.go`.
fn go_package(within: &str) -> Index {
    let go = |path: &str| format!("scip-go gomod example.com/m v1 `example.com/m/pkg`/{path}");
    let mut a = File::new(
        &format!("{within}pkg/a.go"),
        "package pkg\ntype A struct {\n\tb *B\n}",
    );
    a.define(&go("A#"), kind::STRUCT, 1, "A", (1, 3));
    a.define(&go("A#b."), kind::FIELD, 2, "b", (2, 2));
    a.refer(&go("B#"), 2, "B");
    let mut b = File::new(
        &format!("{within}pkg/b.go"),
        "package pkg\ntype B struct {\n\tn int\n}\nfunc (b *B) Up() {\n\tb.n++\n}",
    );
    b.define(&go("B#"), kind::STRUCT, 1, "B", (1, 3));
    b.define(&go("B#n."), kind::FIELD, 2, "n", (2, 2));
    b.define(&go("B#Up()."), kind::METHOD, 4, "Up", (4, 6));
    b.refer(&go("B#n."), 5, "n");
    index(&[a, b])
}

/// A vocabulary of [`go_package`] whose box `bee` owns `pkg/b.go`, and
/// `web` a folder the code does not have.
const GO_FILES: &str = r#"{
  "nodes": {
    "m": { "name": "M" },
    "pkg": { "name": "Package", "claims": ["example.com/m/pkg"] },
    "bee": { "name": "B's file", "files": ["pkg/b.go"] },
    "web": { "name": "Web", "files": ["web/"] }
  },
  "top": { "center": "m" },
  "levels": { "m": { "box": [0, 0, 600, 400], "parts": { "pkg": [0, 0], "bee": [300, 0], "web": [0, 200] } } }
}"#;

/// A vocabulary of [`go_package`] told by hand, whose boxes own a file
/// of the package each, and `web` a folder the code does not have.
const GO_BY_HAND: &str = r#"{
  "nodes": {
    "m": { "name": "M", "lines": "hand" },
    "pkg": { "name": "Package", "lines": "hand", "files": ["pkg/a.go"] },
    "bee": { "name": "B's file", "lines": "hand", "files": ["pkg/b.go"] },
    "web": { "name": "Web", "lines": "hand", "files": ["web"] }
  },
  "top": { "center": "m" },
  "levels": { "m": { "box": [0, 0, 600, 400], "parts": { "pkg": [0, 0], "bee": [300, 0], "web": [0, 200] } } }
}"#;

#[test]
fn a_box_can_own_files_where_a_package_is_the_smallest_module() {
    let map = generated(GO_BY_HAND, &go_package(""));
    assert_eq!(map.types["example.com/m/pkg/A"].owner, "pkg");
    assert_eq!(map.types["example.com/m/pkg/B"].owner, "bee");
    assert!(map.types["example.com/m/pkg/B"].fields[0].uses[0].writes);
    assert_eq!(map.types["example.com/m/pkg/A"].fields[0].to, ["bee"]);
    // Each opens on its own types of the one package.
    assert_eq!(shown_in_level(&map, "pkg"), ["example.com/m/pkg/A"]);
    assert_eq!(shown_in_level(&map, "bee"), ["example.com/m/pkg/B"]);
}

/// The nodes the level inside `opened` places, in id order.
fn shown_in_level<'m>(map: &'m Generated, opened: &str) -> Vec<&'m str> {
    map.levels[opened]
        .parts
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn a_repositorys_map_claims_files_from_the_repositorys_folder() {
    // The project's index has the repository's files under its folder;
    // the repository's map names them from the repository's.
    let index = go_package("directories/m/");
    let vocabulary = Vocabulary::parse(GO_BY_HAND).unwrap();
    let none = BTreeMap::new();
    let map = generate(&index, &vocabulary, "directories/m/", &[], &none);
    assert_eq!(map.types["example.com/m/pkg/B"].owner, "bee");
    // The file a type is in is the project's, by its path from its
    // folder, as what changed in it is.
    assert_eq!(
        map.types["example.com/m/pkg/B"].file,
        "directories/m/pkg/b.go"
    );
    // From the project's folder, the claims are of no file there is: no
    // box owns the package's types, so the map has none.
    let map = generate(&index, &vocabulary, "", &[], &none);
    assert_eq!(map.types, BTreeMap::new());
    // Nor is a file of another folder claimed from the repository's.
    let index = go_package("directories/other/");
    let map = generate(&index, &vocabulary, "directories/m/", &[], &none);
    assert_eq!(map.types, BTreeMap::new());
}

#[test]
fn a_claim_of_a_file_no_indexer_reads_is_of_a_file_the_code_has() {
    // The commit has scripts and a workflow, which are in no index.
    let index = go_package("directories/m/");
    let vocabulary = GO_FILES.replace(
        r#""files": ["web/"]"#,
        r#""files": ["web/", "scripts", ".github/workflows/ci.yml", "docs"]"#,
    );
    let vocabulary = Vocabulary::parse(&vocabulary).unwrap();
    let tracked = [
        "directories/m/.github/workflows/ci.yml",
        "directories/m/scripts/deploy.sh",
        "directories/m/scripts-old/run.sh",
        "directories/other/docs/a.md",
        "directories/other/web/index.html",
    ]
    .map(str::to_owned);
    let map = generate(
        &index,
        &vocabulary,
        "directories/m/",
        &tracked,
        &BTreeMap::new(),
    );
    // What no commit has is gone still, as is a file of another folder.
    assert_eq!(drift_ids(&map), ["claim-gone:docs", "claim-gone:web/"]);
    // A file of the index is there with none of them told.
    assert_eq!(map.files["directories/m/pkg/b.go"], "bee");
}

#[test]
fn the_projects_folder_gives_no_file_outside_it() {
    let root = crate::scratch::Folder::new();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "fn a() {}").unwrap();
    let elsewhere = crate::scratch::Folder::new();
    std::fs::write(elsewhere.join("secret"), "kept").unwrap();
    assert_eq!(
        Sources::read(&*root, "src/a.rs").as_deref(),
        Some("fn a() {}")
    );
    assert_eq!(
        Sources::read(&*root, "src/../src/a.rs").as_deref(),
        Some("fn a() {}")
    );
    assert_eq!(Sources::read(&*root, "../secret"), None);
    assert_eq!(
        Sources::read(&*root, &elsewhere.join("secret").to_string_lossy()),
        None
    );
    // A link in the project to a file out of it reads as no file; one to a
    // file in it, as that file.
    std::os::unix::fs::symlink(elsewhere.join("secret"), root.join("src/out")).unwrap();
    std::os::unix::fs::symlink(root.join("src/a.rs"), root.join("src/in")).unwrap();
    assert_eq!(Sources::read(&*root, "src/out"), None);
    assert_eq!(
        Sources::read(&*root, "src/in").as_deref(),
        Some("fn a() {}")
    );
}

#[test]
fn a_documentation_reads_to_its_first_sentence_and_a_signature_to_its_code() {
    let info = SymbolInformation {
        documentation: vec![
            "```rust\npub fn run(&mut self)\n```".to_owned(),
            "---\nRuns  the server: until it ends.\nThen stops.".to_owned(),
        ],
        ..SymbolInformation::default()
    };
    assert_eq!(doc_of(Some(&info)), "Runs the server:");
    assert_eq!(sig_of(Some(&info), &[], 0), "pub fn run(&mut self)");
    assert_eq!(sig_of(None, &["  fn  a() {".to_owned()], 0), "fn a() {");
    assert_eq!(doc_of(None), "");
}

#[test]
fn members_of_one_name_keep_their_own_uses() {
    let mut x = File::new(
        "src/x.rs",
        "pub struct X {}\n\
         impl Display for X {\n    \
             fn fmt(&self) {}\n\
         }\n\
         impl X {\n    \
             fn fmt(&self) {}\n\
         }\n\
         fn use_them(x: X) {\n    \
             Display::fmt(&x);\n    \
             x.fmt();\n\
         }",
    );
    x.define(&rust("x/X#"), kind::STRUCT, 0, "X", (0, 0));
    x.define(
        &rust("x/impl#[X][Display]fmt()."),
        kind::METHOD,
        2,
        "fmt",
        (2, 2),
    );
    x.define(&rust("x/impl#[X]fmt()."), kind::METHOD, 5, "fmt", (5, 5));
    x.define(
        &rust("x/use_them()."),
        kind::FUNCTION,
        7,
        "use_them",
        (7, 10),
    );
    x.refer(&rust("x/impl#[X][Display]fmt()."), 8, "fmt");
    x.refer(&rust("x/impl#[X]fmt()."), 9, "fmt");
    // Overloads, as scip-java tells them apart.
    let java = |path: &str| format!("scip-java maven app 1.0 shop/{path}");
    let mut t = File::new(
        "shop/T.java",
        "class T {\n  void m() {}\n  void m(int a) {}\n  void call() {\n    m();\n    m(1);\n  }\n}",
    );
    t.define(&java("T#"), kind::CLASS, 0, "T", (0, 7));
    t.define(&java("T#m()."), kind::METHOD, 1, "m", (1, 1));
    t.define(&java("T#m(+1)."), kind::METHOD, 2, "m", (2, 2));
    t.define(&java("T#call()."), kind::METHOD, 3, "call", (3, 6));
    t.refer(&java("T#m()."), 4, "m");
    t.refer(&java("T#m(+1)."), 5, "m");
    let vocabulary = r#"{
      "nodes": { "app": { "name": "App", "lines": "hand" },
                 "x": { "name": "X", "lines": "hand", "files": ["src/x.rs"] },
                 "shop": { "name": "Shop", "lines": "hand", "files": ["shop"] } },
      "top": { "center": "app" }
    }"#;
    let map = generated(vocabulary, &index(&[x, t]));
    let uses = |ty: &str| -> Vec<(String, Vec<usize>)> {
        map.types[ty]
            .functions
            .iter()
            .map(|function| {
                (
                    function.key.clone(),
                    function.uses.iter().map(|used| used.line).collect(),
                )
            })
            .collect()
    };
    assert_eq!(
        uses("app/x/X"),
        [
            ("app/x/X::fmt#Display".to_owned(), vec![9]),
            ("app/x/X::fmt".to_owned(), vec![10]),
        ]
    );
    assert_eq!(
        uses("app/shop/T"),
        [
            ("app/shop/T::m".to_owned(), vec![5]),
            ("app/shop/T::m(+1)".to_owned(), vec![6]),
            ("app/shop/T::call".to_owned(), vec![]),
        ]
    );
}

#[test]
fn each_indexer_of_a_mixed_index_marks_imports_and_writes_its_own_way() {
    // The Rust indexer marks neither imports nor writes: what a file
    // names above its first definition is taken for an import, and a
    // write is told from the text.
    let mut server = File::new(
        "src/server.rs",
        "/// Serves what a [`Store`] keeps.\n\
         pub struct Server {\n    \
             store: Store,\n    \
             count: usize,\n\
         }\n\
         impl Server {\n    \
             pub fn run(&mut self) {\n        \
                 self.count = 2;\n    \
             }\n\
         }",
    );
    server.define(&rust("server/Server#"), kind::STRUCT, 1, "Server", (0, 4));
    server.refer(&rust("store/Store#"), 0, "Store");
    server.define(
        &rust("server/Server#store."),
        kind::FIELD,
        2,
        "store",
        (2, 2),
    );
    server.refer(&rust("store/Store#"), 2, "Store");
    server.define(
        &rust("server/Server#count."),
        kind::FIELD,
        3,
        "count",
        (3, 3),
    );
    server.define(
        &rust("server/impl#[Server]run()."),
        kind::METHOD,
        6,
        "run",
        (6, 8),
    );
    server.refer(&rust("server/Server#count."), 7, "count");
    let mut store = File::new("src/store.rs", "pub struct Store {}");
    store.define(&rust("store/Store#"), kind::STRUCT, 0, "Store", (0, 0));
    // A document of another indexer, which marks imports and writes by
    // their roles: what it names above its first definition with no such
    // role is no import, and what it marks is a write whatever the text.
    let ts = |file: &str, path: &str| format!("scip-typescript npm web 1.0.0 `{file}`/{path}");
    let mut main = File::new(
        "web/main.ts",
        "import { go } from './go';\n\
         @logged(Log)\n\
         class Panel {\n  \
           n = 0;\n  \
           bump() {\n    \
             swap(this.n);\n  \
           }\n\
         }",
    );
    main.refer_as(&ts("main.ts", "go()."), 0, "go", role::IMPORT);
    main.refer(&ts("log.ts", "Log#"), 1, "Log");
    main.define(&ts("main.ts", "Panel#"), kind::CLASS, 2, "Panel", (1, 7));
    // The index gives the lines it spans to a function, not to a property.
    main.refer_as(&ts("main.ts", "Panel#n."), 3, "n", role::DEFINITION);
    main.symbols.push(SymbolInformation {
        symbol: ts("main.ts", "Panel#n."),
        kind: kind::PROPERTY,
        ..SymbolInformation::default()
    });
    main.define(
        &ts("main.ts", "Panel#bump()."),
        kind::METHOD,
        4,
        "bump",
        (4, 6),
    );
    main.refer_as(&ts("main.ts", "Panel#n."), 5, "n", role::WRITE_ACCESS);
    let mut log = File::new("web/log.ts", "export class Log {}");
    log.define(&ts("log.ts", "Log#"), kind::CLASS, 0, "Log", (0, 0));
    let vocabulary = r#"{
      "nodes": { "app": { "name": "App", "lines": "hand" },
                 "server": { "name": "Server", "lines": "hand", "files": ["src/server.rs"] },
                 "store": { "name": "Store", "lines": "hand", "files": ["src/store.rs"] },
                 "web": { "name": "Web", "lines": "hand", "files": ["web"] } },
      "top": { "center": "app" },
      "levels": { "app": { "box": [0, 0, 800, 500],
                           "parts": { "server": [0, 0], "store": [300, 0], "web": [0, 200] } } }
    }"#;
    let map = generated(vocabulary, &index(&[server, store, main, log]));
    let uses = |ty: &str| -> Vec<(&str, usize, &str)> {
        map.types[ty]
            .uses
            .iter()
            .map(|used| (used.file.as_str(), used.line, used.within.as_str()))
            .collect()
    };
    // The store named above the server's first definition is an import
    // still, and no use; the one its field names is.
    assert_eq!(
        uses("app/store/Store"),
        [("src/server.rs", 3, "Server.store")]
    );
    assert!(map.types["app/server/Server"].fields[1].uses[0].writes);
    // The log named above the panel is a use, and the write is one.
    assert_eq!(uses("web/log.ts/Log"), [("web/main.ts", 2, "Panel")]);
    assert!(map.types["web/main.ts/Panel"].fields[0].uses[0].writes);
}

#[test]
fn a_broken_range_in_the_index_neither_hangs_nor_panics() {
    let mut a = File::new(
        "src/a.rs",
        "pub struct A {\n    b: B,\n}\npub struct B {}\nfn f() {}",
    );
    a.define(&rust("a/A#"), kind::STRUCT, 0, "A", (0, 2));
    // A field that runs to the end of the numbers, and a function that
    // ends before it starts.
    a.define(
        &rust("a/A#b."),
        kind::FIELD,
        1,
        "b",
        (1, usize::try_from(i32::MAX).unwrap()),
    );
    a.refer(&rust("a/B#"), 1, "B");
    a.define(&rust("a/B#"), kind::STRUCT, 3, "B", (3, 3));
    a.define(&rust("a/f()."), kind::FUNCTION, 4, "f", (4, 1));
    let vocabulary = r#"{ "nodes": { "app": { "name": "App", "lines": "hand" },
                                     "a": { "name": "A", "lines": "hand", "files": ["src/a.rs"] } },
                          "top": { "center": "app" } }"#;
    let map = generated(vocabulary, &index(&[a]));
    assert_eq!(map.types["app/a/A"].fields[0].to, ["app/a/B"]);
}

#[test]
fn documents_of_one_path_give_the_same_map_in_either_order() {
    let file = |name: &str| {
        let mut file = File::new("src/a.rs", "pub struct A {}\npub struct B {}");
        let line = usize::from(name == "B");
        file.define(
            &rust(&format!("a/{name}#")),
            kind::STRUCT,
            line,
            name,
            (line, line),
        );
        file
    };
    let vocabulary = r#"{ "nodes": { "app": { "name": "App", "lines": "hand" },
                                     "a": { "name": "A", "lines": "hand", "files": ["src/a.rs"] } },
                          "top": { "center": "app" } }"#;
    let one = serde_json::to_vec(&generated(vocabulary, &index(&[file("A"), file("B")]))).unwrap();
    let other =
        serde_json::to_vec(&generated(vocabulary, &index(&[file("B"), file("A")]))).unwrap();
    assert_eq!(one, other);
}

/// A box `mid` of types between two others: `West`, whose field names
/// the type of the box `west`, `East`, whose field names that of `east`,
/// and three that name nothing.
fn sides() -> Index {
    let mut mid = File::new(
        "src/mid.rs",
        "pub struct West {\n    w: W,\n}\npub struct East {\n    e: E,\n}\n\
         pub struct A {}\npub struct B {}\npub struct C {}",
    );
    mid.define(&rust("mid/West#"), kind::STRUCT, 0, "West", (0, 2));
    mid.define(&rust("mid/West#w."), kind::FIELD, 1, "w", (1, 1));
    mid.refer(&rust("west/W#"), 1, "W");
    mid.define(&rust("mid/East#"), kind::STRUCT, 3, "East", (3, 5));
    mid.define(&rust("mid/East#e."), kind::FIELD, 4, "e", (4, 4));
    mid.refer(&rust("east/E#"), 4, "E");
    for (line, name) in [(6, "A"), (7, "B"), (8, "C")] {
        mid.define(
            &rust(&format!("mid/{name}#")),
            kind::STRUCT,
            line,
            name,
            (line, line),
        );
    }
    let mut west = File::new("src/west.rs", "pub struct W {}");
    west.define(&rust("west/W#"), kind::STRUCT, 0, "W", (0, 0));
    let mut east = File::new("src/east.rs", "pub struct E {}");
    east.define(&rust("east/E#"), kind::STRUCT, 0, "E", (0, 0));
    index(&[mid, west, east])
}

#[test]
fn types_inside_a_box_sit_apart_and_toward_the_boxes_they_name() {
    let project = sides();
    let vocabulary = r#"{
      "nodes": { "app": { "name": "App", "lines": "hand" },
                 "west": { "name": "West", "lines": "hand", "files": ["src/west.rs"] },
                 "mid": { "name": "Mid", "lines": "hand", "files": ["src/mid.rs"] },
                 "east": { "name": "East", "lines": "hand", "files": ["src/east.rs"] } },
      "top": { "center": "app" },
      "levels": { "app": { "box": [-900, -300, 1800, 600],
                           "parts": { "west": [-800, 0], "mid": [0, 0], "east": [800, 0] } } }
    }"#;
    let map = generated(vocabulary, &project);
    let level = &map.levels["mid"];
    let [width, height] = level.size.unwrap();
    let parts: Vec<(&str, [i32; 2])> = level
        .parts
        .iter()
        .map(|(id, &at)| (id.as_str(), at))
        .collect();
    assert_eq!(parts.len(), 5);
    for (index, &(_, [x, y])) in parts.iter().enumerate() {
        // Each card, as wide and high as a card is at least, is inside the
        // level, and clear of every other.
        assert!(x >= 0 && y >= 0 && x + 216 <= width && y + 56 <= height);
        for &(_, [other_x, other_y]) in &parts[index + 1..] {
            assert!((x - other_x).abs() >= 216 || (y - other_y).abs() >= 56);
        }
    }
    let x = |id: &str| level.parts[id][0];
    let all: Vec<i32> = parts.iter().map(|&(_, [x, _])| x).collect();
    assert_eq!(x("app/mid/West"), *all.iter().min().unwrap());
    assert!(x("app/mid/West") < x("app/mid/East"));
    assert_eq!(generated(vocabulary, &project), map);
}

/// The x of the type of `mid` named `name`, inside `mid`'s level of `map`.
fn x_in_mid(map: &Generated, name: &str) -> i32 {
    map.levels["mid"].parts[&format!("app/mid/{name}")][0]
}

#[test]
fn types_sit_toward_a_box_where_coming_in_from_the_left_seats_it() {
    // A person placed `mid` first, and `east` and `west` right of it, in
    // that order; the user, left of the top, comes in at `east`.
    let vocabulary = r#"{
      "nodes": { "app": { "name": "App", "lines": "hand" },
                 "user": { "name": "User", "kind": "outside", "lines": "hand" },
                 "west": { "name": "West", "lines": "hand", "files": ["src/west.rs"] },
                 "mid": { "name": "Mid", "lines": "hand", "files": ["src/mid.rs"] },
                 "east": { "name": "East", "lines": "hand", "files": ["src/east.rs"] } },
      "top": { "center": "app", "left": ["user"], "lines": [{ "from": "user", "to": "app" }] },
      "levels": { "app": { "box": [-100, -300, 2000, 600],
                           "outer": { "user": ["left", 0] },
                           "parts": { "mid": [0, 0], "east": [800, 0], "west": [1600, 0] },
                           "lines": [{ "from": "user", "to": "east" }] } }
    }"#;
    let map = generated(vocabulary, &sides());
    // So `east` takes the place furthest left, and `mid` the next: the
    // type that names `east` sits left of the one that names `west`.
    assert_eq!(
        line_ways(&map, "mid"),
        [
            ("app/mid/East", "east", false),
            ("app/mid/West", "west", false)
        ]
    );
    assert!(x_in_mid(&map, "East") < x_in_mid(&map, "West"));
}

/// [`sides`], with `mid` in a box of its own, `group`, between `west`
/// and `east`; the group's level shows beside it what `beside` writes,
/// and has the lines `lines` writes.
fn sides_grouped(beside: &str, lines: &str) -> String {
    format!(
        r#"{{
          "nodes": {{ "app": {{ "name": "App", "lines": "hand" }},
                     "west": {{ "name": "West", "lines": "hand", "files": ["src/west.rs"] }},
                     "group": {{ "name": "Group", "lines": "hand" }},
                     "mid": {{ "name": "Mid", "lines": "hand", "files": ["src/mid.rs"] }},
                     "east": {{ "name": "East", "lines": "hand", "files": ["src/east.rs"] }} }},
          "top": {{ "center": "app" }},
          "levels": {{
            "app": {{ "box": [-100, -300, 1400, 600],
                     "parts": {{ "west": [0, 0], "group": [400, 0], "east": [800, 0] }} }},
            "group": {{ "box": [0, 0, 600, 400],
                       "outer": {{ {beside} }},
                       "parts": {{ "mid": [100, 100] }},
                       "lines": [{lines}] }}
          }}
        }}"#
    )
}

#[test]
fn types_in_a_level_that_places_nothing_around_it_sit_toward_the_boxes_above() {
    // The group's level places nothing around its box: the level above
    // stays around it, `west` left of where the group sits there and
    // `east` right of it, and the types of `mid` are wired to them, and
    // sit toward them.
    let map = generated(&sides_grouped("", ""), &sides());
    assert_eq!(
        line_ways(&map, "mid"),
        [
            ("app/mid/East", "east", false),
            ("app/mid/West", "west", false)
        ]
    );
    assert!(x_in_mid(&map, "West") < x_in_mid(&map, "East"));
}

#[test]
fn types_in_a_level_that_tells_what_is_beside_it_are_wired_to_that_alone() {
    // The group's level tells what its lines reach beside its box, and
    // shows no more of the level above: the line to `east` goes on to
    // the edge of `mid` as it opens, and no type of `mid` is wired to a
    // box, so they sit as those wired to nothing do, in name order.
    let map = generated(
        &sides_grouped(
            r#""east": ["left", 0]"#,
            r#"{ "from": "mid", "to": "east" }"#,
        ),
        &sides(),
    );
    assert_eq!(line_ways(&map, "mid"), [("mid", "east", false)]);
    let mut read: Vec<(i32, i32, &str)> = map.levels["mid"]
        .parts
        .iter()
        .map(|(id, &[x, y])| (y, x, map.types[id].name.as_str()))
        .collect();
    read.sort_unstable();
    let names: Vec<&str> = read.iter().map(|&(_, _, name)| name).collect();
    assert_eq!(names, ["A", "B", "C", "East", "West"]);
}

/// A box `mid` of types: `Holder`, whose field names `Kept`, then, in
/// the file, `loose` named nothing and naming nothing.
fn holder_and(loose: &[&str]) -> Index {
    let text: String =
        std::iter::once("pub struct Holder {\n    kept: Kept,\n}\npub struct Kept {}\n".to_owned())
            .chain(loose.iter().map(|name| format!("pub struct {name} {{}}\n")))
            .collect();
    let mut mid = File::new("src/mid.rs", &text);
    mid.define(&rust("mid/Holder#"), kind::STRUCT, 0, "Holder", (0, 2));
    mid.define(&rust("mid/Holder#kept."), kind::FIELD, 1, "kept", (1, 1));
    mid.refer(&rust("mid/Kept#"), 1, "Kept");
    mid.define(&rust("mid/Kept#"), kind::STRUCT, 3, "Kept", (3, 3));
    for (index, name) in loose.iter().enumerate() {
        let line = 4 + index;
        mid.define(
            &rust(&format!("mid/{name}#")),
            kind::STRUCT,
            line,
            name,
            (line, line),
        );
    }
    index(&[mid])
}

const MID: &str = r#"{ "nodes": { "app": { "name": "App", "lines": "hand" },
                                  "mid": { "name": "Mid", "lines": "hand", "files": ["src/mid.rs"] } },
                       "top": { "center": "app" },
                       "levels": { "app": { "box": [0, 0, 600, 400], "parts": { "mid": [0, 0] } } } }"#;

#[test]
fn types_end_where_no_trade_of_cells_shortens_their_lines() {
    // Cards in a chain, a hub that every fifth is wired to, and from
    // each a line to one elsewhere in name order, which `spread` picks;
    // fewer than fill a grid, which leaves cells to move to.
    for (count, spread) in [(23, 7), (37, 11), (58, 37), (71, 29), (94, 53)] {
        let ids: Vec<String> = (0..count).map(|index| format!("t{index:02}")).collect();
        let mut lines: BTreeSet<(String, String)> = BTreeSet::new();
        for index in 1..count {
            lines.insert((ids[index - 1].clone(), ids[index].clone()));
            if index % 5 == 0 {
                lines.insert((ids[0].clone(), ids[index].clone()));
            }
            let other = (index * spread + 11) % count;
            if other != index {
                lines.insert((ids[index.min(other)].clone(), ids[index.max(other)].clone()));
            }
        }
        let cards: Vec<super::layout::Card> = ids
            .iter()
            .map(|id| super::layout::Card { id, name: id })
            .collect();
        let (_, parts) =
            super::layout::types(&cards, &lines, &BTreeSet::new(), &BTreeMap::new(), [0, 0]);
        let length = |parts: &BTreeMap<String, [i32; 2]>| -> f64 {
            lines
                .iter()
                .map(|(from, to)| {
                    let (a, b) = (parts[from], parts[to]);
                    f64::from(a[0] - b[0]).hypot(f64::from(a[1] - b[1]))
                })
                .sum()
        };
        let placed = length(&parts);
        let taken: BTreeSet<[i32; 2]> = parts.values().copied().collect();
        assert_eq!(
            taken.len(),
            count,
            "each of {count} cards in a cell of its own"
        );
        let across: BTreeSet<i32> = taken.iter().map(|at| at[0]).collect();
        let down: BTreeSet<i32> = taken.iter().map(|at| at[1]).collect();
        let free: Vec<[i32; 2]> = across
            .iter()
            .flat_map(|&x| down.iter().map(move |&y| [x, y]))
            .filter(|cell| !taken.contains(cell))
            .collect();
        assert!(!free.is_empty(), "{count} cards leave no cell free");
        for (index, a) in ids.iter().enumerate() {
            for b in &ids[index + 1..] {
                let mut traded = parts.clone();
                traded.insert(a.clone(), parts[b]);
                traded.insert(b.clone(), parts[a]);
                let shorter = placed - length(&traded);
                assert!(
                    shorter < 1e-3,
                    "of {count}, {a} and {b} trading cells: {shorter}"
                );
            }
            for &cell in &free {
                let mut moved = parts.clone();
                moved.insert(a.clone(), cell);
                let shorter = placed - length(&moved);
                assert!(
                    shorter < 1e-3,
                    "of {count}, {a} moving to {cell:?}: {shorter}"
                );
            }
        }
    }
}

#[test]
fn types_wired_to_nothing_follow_the_others_apart_in_name_order() {
    let map = generated(
        MID,
        &holder_and(&["Zebra", "Mango", "Apple", "Lime", "Fig"]),
    );
    let level = &map.levels["mid"];
    let wired: BTreeSet<&str> = level
        .lines
        .iter()
        .flat_map(|line| [line.from.as_str(), line.to.as_str()])
        .collect();
    assert_eq!(wired, BTreeSet::from(["app/mid/Holder", "app/mid/Kept"]));
    let mut loose: Vec<(i32, i32, &str)> = level
        .parts
        .iter()
        .filter(|(id, _)| !wired.contains(id.as_str()))
        .map(|(id, &[x, y])| (y, x, map.types[id].name.as_str()))
        .collect();
    loose.sort_unstable();
    // Read in rows, left to right, they are in name order, not the file's.
    let names: Vec<&str> = loose.iter().map(|&(_, _, name)| name).collect();
    assert_eq!(names, ["Apple", "Fig", "Lime", "Mango", "Zebra"]);
    // They sit below those wired, further from them than their own rows
    // are from each other.
    let wired_bottom = wired.iter().map(|id| level.parts[*id][1]).max().unwrap();
    let rows: BTreeSet<i32> = loose.iter().map(|&(y, _, _)| y).collect();
    let rows: Vec<i32> = rows.into_iter().collect();
    assert!(rows.len() >= 2);
    assert!(rows[0] - wired_bottom > rows[1] - rows[0]);
    assert_eq!(
        generated(
            MID,
            &holder_and(&["Zebra", "Mango", "Apple", "Lime", "Fig"])
        ),
        map
    );
}

#[test]
fn a_type_wired_to_nothing_leaves_those_wired_where_they_were() {
    use super::layout::{Card, types};
    let card = |id: &'static str| Card { id, name: id };
    let wired = ["A", "B", "C", "D", "E", "F", "G"];
    let lines: BTreeSet<(String, String)> = [
        ("A", "B"),
        ("B", "C"),
        ("C", "west"),
        ("D", "east"),
        ("E", "D"),
        ("F", "G"),
        ("G", "west"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_owned(), b.to_owned()))
    .collect();
    let around = BTreeMap::from([("west", [-800, 0]), ("mid", [0, 0]), ("east", [800, 0])]);
    let cards: Vec<Card> = wired.into_iter().map(card).collect();
    let (_, alone) = types(&cards, &lines, &BTreeSet::new(), &around, [0, 0]);
    // However many come, wherever their names sort, until the level is
    // as wide as it grows.
    let mut cards = cards;
    for name in [
        "0", "Ca", "Zz", "1", "Ab", "Y", "2", "Fa", "X", "3", "W", "4",
    ] {
        cards.push(card(name));
        let (_, with) = types(&cards, &lines, &BTreeSet::new(), &around, [0, 0]);
        for id in wired {
            assert_eq!(with[id], alone[id], "{id} with {name}");
        }
    }
    // The cards' order does not matter.
    let forth = types(&cards, &lines, &BTreeSet::new(), &around, [0, 0]);
    cards.reverse();
    assert_eq!(
        types(&cards, &lines, &BTreeSet::new(), &around, [0, 0]),
        forth
    );
}

/// A box `mid`: `Keys`, whose function names `Open` and `Close`, and
/// `Probe` in a test; and `Holder`, whose field holds `Open`, which its
/// function names too.
fn handlers() -> Index {
    let mut mid = File::new(
        "src/mid.rs",
        "pub struct Keys {}\n\
         impl Keys {\n    \
             fn bind(&self) {\n        \
                 on(Open, Close);\n        \
                 check(Probe);\n    \
             }\n\
         }\n\
         pub struct Open {}\n\
         pub struct Close {}\n\
         pub struct Probe {}\n\
         pub struct Holder {\n    \
             open: Open,\n\
         }\n\
         impl Holder {\n    \
             fn again(&self) {\n        \
                 on(Open);\n    \
             }\n\
         }",
    );
    mid.define(&rust("mid/Keys#"), kind::STRUCT, 0, "Keys", (0, 0));
    mid.define(
        &rust("mid/impl#[Keys]bind()."),
        kind::METHOD,
        2,
        "bind",
        (2, 5),
    );
    mid.refer(&rust("mid/Open#"), 3, "Open");
    mid.refer(&rust("mid/Close#"), 3, "Close");
    mid.refer_as(&rust("mid/Probe#"), 4, "Probe", role::TEST);
    for (line, name) in [(7, "Open"), (8, "Close"), (9, "Probe")] {
        mid.define(
            &rust(&format!("mid/{name}#")),
            kind::STRUCT,
            line,
            name,
            (line, line),
        );
    }
    mid.define(&rust("mid/Holder#"), kind::STRUCT, 10, "Holder", (10, 12));
    mid.define(&rust("mid/Holder#open."), kind::FIELD, 11, "open", (11, 11));
    mid.refer(&rust("mid/Open#"), 11, "Open");
    mid.define(
        &rust("mid/impl#[Holder]again()."),
        kind::METHOD,
        14,
        "again",
        (14, 16),
    );
    mid.refer(&rust("mid/Open#"), 15, "Open");
    index(&[mid])
}

#[test]
fn a_type_a_function_names_gets_a_line_drawn_while_an_end_is_chosen() {
    let map = generated(MID, &handlers());
    let line =
        |from: &str, to: &str, weak| (format!("app/mid/{from}"), format!("app/mid/{to}"), weak);
    // The field's line is always drawn, and is the only one between its
    // two types; what only a function names is drawn while an end is
    // chosen; what only a test names has no line.
    assert_eq!(
        line_ends(&map, "mid"),
        [
            line("Holder", "Open", false),
            line("Keys", "Close", true),
            line("Keys", "Open", true),
        ]
    );
    // A type a function names is wired, so it sits with the others, and
    // the one nothing names after them.
    let level = &map.levels["mid"];
    let y = |name: &str| level.parts[&format!("app/mid/{name}")][1];
    for name in ["Keys", "Open", "Close", "Holder"] {
        assert!(y(name) < y("Probe"), "{name}");
    }
}

/// The place of each card in `parts`, as a column and a row of the grid.
fn cells(parts: &BTreeMap<String, [i32; 2]>) -> BTreeMap<&str, (i32, i32)> {
    let xs: BTreeSet<i32> = parts.values().map(|at| at[0]).collect();
    let ys: BTreeSet<i32> = parts.values().map(|at| at[1]).collect();
    let nth = |all: &BTreeSet<i32>, one: i32| {
        i32::try_from(all.iter().position(|&each| each == one).unwrap()).unwrap()
    };
    parts
        .iter()
        .map(|(id, at)| (id.as_str(), (nth(&xs, at[0]), nth(&ys, at[1]))))
        .collect()
}

#[test]
fn the_type_most_lines_end_on_sits_in_the_middle_of_those_it_names() {
    use super::layout::{Card, types};
    let card = |id: &'static str| Card { id, name: id };
    // `Hub` names fourteen types in its functions, and comes last by
    // name; `Kept` it holds in a field.
    let named = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N",
    ];
    let mut cards: Vec<Card> = named.into_iter().map(card).collect();
    cards.extend([card("Kept"), card("Zz Hub")]);
    let weak: BTreeSet<(String, String)> = named
        .into_iter()
        .map(|name| ("Zz Hub".to_owned(), name.to_owned()))
        .collect();
    let lines = BTreeSet::from([("Zz Hub".to_owned(), "Kept".to_owned())]);
    let around = BTreeMap::new();
    let (_, parts) = types(&cards, &lines, &weak, &around, [0, 0]);
    let at = cells(&parts);
    let (columns, rows) = (
        at.values().map(|cell| cell.0).max().unwrap() + 1,
        at.values().map(|cell| cell.1).max().unwrap() + 1,
    );
    // Sixteen cards, on a grid of five columns and four rows: the hub is
    // on no edge of it.
    assert_eq!((columns, rows), (5, 4));
    let hub = at["Zz Hub"];
    assert!(0 < hub.0 && hub.0 < columns - 1, "{hub:?}");
    assert!(0 < hub.1 && hub.1 < rows - 1, "{hub:?}");
    // The cells around it are all taken by what it names, and the one it
    // holds, whose line is always drawn, is right above or below it.
    let beside = at
        .values()
        .filter(|cell| **cell != hub && (cell.0 - hub.0).abs() <= 1 && (cell.1 - hub.1).abs() <= 1)
        .count();
    assert_eq!(beside, 8);
    let kept = at["Kept"];
    assert_eq!((kept.0, (kept.1 - hub.1).abs()), (hub.0, 1));
    // The cards' order does not matter.
    cards.reverse();
    assert_eq!(types(&cards, &lines, &weak, &around, [0, 0]).1, parts);
}

#[test]
fn two_types_many_lines_end_on_each_keep_what_they_name_on_their_side() {
    use super::layout::{Card, types};
    let card = |id: &'static str| Card { id, name: id };
    // Two hubs, one holding the other, each naming five types of its own,
    // whose names sort between each other's.
    let (left, right) = (
        ["A1", "C1", "E1", "G1", "I1"],
        ["B2", "D2", "F2", "H2", "J2"],
    );
    let cards: Vec<Card> = left
        .into_iter()
        .chain(right)
        .chain(["One", "Two"])
        .map(card)
        .collect();
    let weak: BTreeSet<(String, String)> = left
        .into_iter()
        .map(|name| ("One", name))
        .chain(right.into_iter().map(|name| ("Two", name)))
        .map(|(hub, name)| (hub.to_owned(), name.to_owned()))
        .collect();
    let lines = BTreeSet::from([("One".to_owned(), "Two".to_owned())]);
    let (_, parts) = types(&cards, &lines, &weak, &BTreeMap::new(), [0, 0]);
    let far = |a: &str, b: &str| {
        let (a, b) = (parts[a], parts[b]);
        f64::from((a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)).sqrt()
    };
    // Each named type is nearer the hub that names it than the other.
    for name in left {
        assert!(far(name, "One") < far(name, "Two"), "{name}");
    }
    for name in right {
        assert!(far(name, "Two") < far(name, "One"), "{name}");
    }
}

#[test]
fn a_map_generates_from_what_real_indexers_wrote() {
    use crate::scip::fixtures;
    // The index an indexer wrote, with the text of its one file in it.
    let with_text = |index: &[u8], (path, text): (&str, &str)| {
        let mut index = Index::decode(index).unwrap();
        for document in &mut index.documents {
            assert_eq!(document.relative_path, path);
            text.clone_into(&mut document.text);
        }
        index
    };
    let vocabulary = |file: &str| {
        format!(
            r#"{{ "nodes": {{ "shop": {{ "name": "Shop", "lines": "hand" }},
                             "cart": {{ "name": "Cart", "lines": "hand", "files": ["{file}"] }} }},
                 "top": {{ "center": "shop" }},
                 "levels": {{ "shop": {{ "box": [0, 0, 400, 300], "parts": {{ "cart": [0, 0] }} }} }} }}"#
        )
    };
    let go = generated(
        &vocabulary(fixtures::GO_FILE.0),
        &with_text(fixtures::GO_INDEX, fixtures::GO_FILE),
    );
    let rust = generated(
        &vocabulary(fixtures::RUST_FILE.0),
        &with_text(fixtures::RUST_INDEX, fixtures::RUST_FILE),
    );
    for (map, cart, add) in [
        (&go, "example.com/shop/Cart", "example.com/shop/Cart::Add"),
        (&rust, "shop/Cart", "shop/Cart::add"),
    ] {
        let ty = &map.types[cart];
        assert_eq!(ty.owner, "cart");
        assert_eq!(ty.kind, "struct");
        let fields: Vec<&str> = ty.fields.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(fields, ["items", "count"]);
        assert_eq!(ty.functions[0].key, add);
        // Both fields are written in the function, `items` once of the two
        // times it is named.
        let calls: Vec<(&str, usize, bool)> = ty.functions[0]
            .calls
            .iter()
            .map(|call| (call.name.as_str(), call.count, call.writes))
            .collect();
        assert!(calls.contains(&("Cart.count", 1, true)), "{calls:?}");
        assert!(ty.fields[1].uses[0].writes);
        assert!(map.levels["cart"].parts.contains_key(cart));
    }
    let items: Vec<bool> = go.types["example.com/shop/Cart"].fields[0]
        .uses
        .iter()
        .map(|used| used.writes)
        .collect();
    assert_eq!(items, [true, false]);
    assert_eq!(
        rust.types["shop/Cart"].functions[0].doc,
        "Puts an item in the cart."
    );
}

mod rules;
mod states;

/// An app two drivers start: a screen, whose view draws by the core and
/// a helper; a tool, which runs the core and draws the view; the core,
/// which holds its data; helpers, one that the view calls and one that
/// nothing does, each naming a type; and a box nothing calls.
fn driven() -> Index {
    let mut ui = File::new(
        "src/ui.rs",
        "pub struct View {}\n\
         impl View {\n    \
             pub fn draw(&self) {\n        \
                 Core::work();\n        \
                 helper();\n    \
             }\n\
         }",
    );
    ui.define(&rust("ui/View#"), kind::STRUCT, 0, "View", (0, 0));
    ui.define(
        &rust("ui/impl#[View]draw()."),
        kind::METHOD,
        2,
        "draw",
        (2, 5),
    );
    ui.refer(&rust("core/impl#[Core]work()."), 3, "work");
    ui.refer(&rust("util/helper()."), 4, "helper");

    let mut core = File::new(
        "src/core.rs",
        "pub struct Core {\n    \
             data: Data,\n\
         }\n\
         impl Core {\n    \
             pub fn work() {}\n\
         }\n\
         pub struct Data {}",
    );
    core.define(&rust("core/Core#"), kind::STRUCT, 0, "Core", (0, 2));
    core.define(&rust("core/Core#data."), kind::FIELD, 1, "data", (1, 1));
    core.refer(&rust("core/Data#"), 1, "Data");
    core.define(
        &rust("core/impl#[Core]work()."),
        kind::METHOD,
        4,
        "work",
        (4, 4),
    );
    core.define(&rust("core/Data#"), kind::STRUCT, 6, "Data", (6, 6));

    let mut util = File::new(
        "src/util.rs",
        "pub fn helper() {\n    \
             Aux {};\n\
         }\n\
         pub fn unused() {\n    \
             Lone {};\n\
         }\n\
         pub struct Aux {}\n\
         pub struct Lone {}",
    );
    util.define(&rust("util/helper()."), kind::FUNCTION, 0, "helper", (0, 2));
    util.refer(&rust("util/Aux#"), 1, "Aux");
    util.define(&rust("util/unused()."), kind::FUNCTION, 3, "unused", (3, 5));
    util.refer(&rust("util/Lone#"), 4, "Lone");
    util.define(&rust("util/Aux#"), kind::STRUCT, 6, "Aux", (6, 6));
    util.define(&rust("util/Lone#"), kind::STRUCT, 7, "Lone", (7, 7));

    let mut tool = File::new(
        "src/tool.rs",
        "pub struct Tool {}\n\
         impl Tool {\n    \
             pub fn run(&self) {\n        \
                 Core::work();\n        \
                 View::draw();\n    \
             }\n\
         }",
    );
    tool.define(&rust("tool/Tool#"), kind::STRUCT, 0, "Tool", (0, 0));
    tool.define(
        &rust("tool/impl#[Tool]run()."),
        kind::METHOD,
        2,
        "run",
        (2, 5),
    );
    tool.refer(&rust("core/impl#[Core]work()."), 3, "work");
    tool.refer(&rust("ui/impl#[View]draw()."), 4, "draw");

    let mut extra = File::new("src/extra.rs", "pub struct Extra {}");
    extra.define(&rust("extra/Extra#"), kind::STRUCT, 0, "Extra", (0, 0));

    index(&[ui, core, util, tool, extra])
}

const DRIVEN: &str = r#"{
  "nodes": {
    "app": { "name": "App" },
    "user": { "name": "User", "kind": "outside" },
    "admin": { "name": "Admin", "kind": "outside" },
    "db": { "name": "Database", "kind": "outside" },
    "ui": { "name": "Screen", "claims": ["app/ui"] },
    "core": { "name": "Core", "claims": ["app/core"] },
    "util": { "name": "Helpers", "claims": ["app/util"] },
    "tool": { "name": "Tool", "claims": ["app/tool"], "lines": "hand" },
    "extra": { "name": "Extra", "claims": ["app/extra"] }
  },
  "top": {
    "center": "app", "drivers": ["user", "admin"], "right": ["db"],
    "lines": [{ "from": "user", "to": "app" }, { "from": "admin", "to": "app" },
              { "from": "app", "to": "db", "both": true }]
  },
  "levels": {
    "app": {
      "box": [0, 0, 1080, 420],
      "outer": { "user": ["left", 80], "admin": ["left", 280], "db": ["right", 180] },
      "parts": { "ui": [60, 80], "core": [380, 80], "util": [700, 80],
                 "tool": [60, 280], "extra": [380, 280] },
      "lines": [{ "from": "user", "to": "ui" }, { "from": "admin", "to": "tool" },
                { "from": "core", "to": "db", "both": true },
                { "from": "tool", "to": "extra", "stops": true }]
    }
  }
}"#;

/// [`driven`], as the vocabulary of a map told by hand is: each box owns
/// a file, every line is a person's, and none stops where it ends.
const DRIVEN_BY_HAND: &str = r#"{
  "nodes": {
    "app": { "name": "App", "lines": "hand" },
    "user": { "name": "User", "kind": "outside", "lines": "hand" },
    "admin": { "name": "Admin", "kind": "outside", "lines": "hand" },
    "db": { "name": "Database", "kind": "outside", "lines": "hand" },
    "ui": { "name": "Screen", "lines": "hand", "files": ["src/ui.rs"] },
    "core": { "name": "Core", "lines": "hand", "files": ["src/core.rs"] },
    "util": { "name": "Helpers", "lines": "hand", "files": ["src/util.rs"] },
    "tool": { "name": "Tool", "lines": "hand", "files": ["src/tool.rs"] },
    "extra": { "name": "Extra", "lines": "hand", "files": ["src/extra.rs"] }
  },
  "top": {
    "center": "app", "drivers": ["user", "admin"], "right": ["db"],
    "lines": [{ "from": "user", "to": "app" }, { "from": "admin", "to": "app" },
              { "from": "app", "to": "db", "both": true }]
  },
  "levels": {
    "app": {
      "box": [0, 0, 1080, 420],
      "outer": { "user": ["left", 80], "admin": ["left", 280], "db": ["right", 180] },
      "parts": { "ui": [60, 80], "core": [380, 80], "util": [700, 80],
                 "tool": [60, 280], "extra": [380, 280] },
      "lines": [{ "from": "user", "to": "ui" }, { "from": "admin", "to": "tool" },
                { "from": "core", "to": "db", "both": true }]
    }
  }
}"#;

/// The slice of `map` that `driver` sets working.
fn slice<'m>(map: &'m Generated, driver: &str) -> &'m Slice {
    map.slices
        .iter()
        .find(|slice| slice.driver == driver)
        .unwrap_or_else(|| panic!("no slice of `{driver}`"))
}

/// The nodes a slice shows inside the level of `opened`, in id order.
fn shown_in<'m>(slice: &'m Slice, opened: &str) -> Vec<&'m str> {
    slice
        .levels
        .get(opened)
        .into_iter()
        .flat_map(|level| level.parts.keys().map(String::as_str))
        .collect()
}

#[test]
fn a_driver_sets_working_what_its_lines_and_the_code_reach_from_it() {
    let map = generated(DRIVEN_BY_HAND, &driven());
    assert_eq!(
        map.slices
            .iter()
            .map(|slice| slice.driver.as_str())
            .collect::<Vec<_>>(),
        ["user", "admin"]
    );

    // The user comes in at the screen, whose view the code leads on from:
    // to the core and what it holds, and, through the one helper the view
    // calls, to the type that names. The line a person drew from the core
    // is followed once the code comes there.
    let user = slice(&map, "user");
    assert_eq!(user.top.left, ["user"]);
    assert_eq!(user.top.drivers, ["user"]);
    assert_eq!(user.top.right, ["db"]);
    assert_eq!(shown_in(user, "app"), ["core", "ui", "util"]);
    assert_eq!(shown_in(user, "ui"), ["app/ui/View"]);
    assert_eq!(shown_in(user, "core"), ["app/core/Core", "app/core/Data"]);
    // Not what the helper nothing calls names, though it is in the box.
    assert_eq!(shown_in(user, "util"), ["app/util/Aux"]);
    assert_eq!(shown_in(&map.slices[0], "tool"), Vec::<&str>::new());
    assert_eq!(
        (user.boxes, user.types, user.outside),
        (3, 4, 1),
        "the screen, the core and the helpers; four types; the database"
    );

    // The admin comes in at the tool, which runs the core and draws the
    // view: the view is the user's way in, so it is shown, and what
    // happens from it, as the helper it calls, is the user's.
    let admin = slice(&map, "admin");
    assert_eq!(admin.top.left, ["admin"]);
    assert_eq!(shown_in(admin, "app"), ["core", "tool", "ui"]);
    assert_eq!(shown_in(admin, "tool"), ["app/tool/Tool"]);
    assert_eq!(shown_in(admin, "ui"), ["app/ui/View"]);
    assert_eq!(shown_in(admin, "core"), ["app/core/Core", "app/core/Data"]);
    assert!(!admin.levels.contains_key("util"));
    // Neither comes to the box nothing calls.
    assert!(!admin.levels.contains_key("extra"));
    assert_eq!(admin.ends, ["app/ui/View"]);
    assert_eq!(user.ends, Vec::<String>::new());

    // A type several drivers reach is in each one's slice, and is no
    // one's own.
    assert_eq!(user.own, ["app/util/Aux"]);
    assert_eq!(admin.own, ["app/tool/Tool"]);

    // The whole map is as it is with no drivers named.
    let whole = generated(
        &DRIVEN_BY_HAND.replace(
            r#""drivers": ["user", "admin"]"#,
            r#""left": ["user", "admin"]"#,
        ),
        &driven(),
    );
    assert_eq!(whole.slices, []);
    assert_eq!(whole.levels, map.levels);
    assert_eq!(whole.types, map.types);
    let json = serde_json::to_value(&whole).unwrap();
    assert!(json.get("slices").is_none());
}

#[test]
fn a_line_is_followed_from_the_end_that_starts_it() {
    // Drawn both ways, the line to the database still starts at the
    // core: turned around, nothing a driver reaches starts it.
    let turned = DRIVEN_BY_HAND
        .replace(
            r#"{ "from": "core", "to": "db", "both": true }"#,
            r#"{ "from": "db", "to": "core", "both": true }"#,
        )
        .replace(
            r#"{ "from": "app", "to": "db", "both": true }"#,
            r#"{ "from": "db", "to": "app", "both": true }"#,
        );
    let map = generated(&turned, &driven());
    for driver in ["user", "admin"] {
        let slice = slice(&map, driver);
        assert!(slice.top.right.is_empty(), "{driver}");
        assert_eq!(slice.outside, 0, "{driver}");
    }
}

#[test]
fn the_types_of_a_slice_are_placed_alone_where_it_leaves_some_out() {
    let map = generated(DRIVEN_BY_HAND, &driven());
    let (user, admin) = (slice(&map, "user"), slice(&map, "admin"));
    // Inside a box, the types a driver reaches are laid out alone.
    let whole = &map.levels["util"];
    let cut = &user.levels["util"];
    assert_eq!(whole.parts.len(), 2);
    assert_eq!(cut.parts.len(), 1);
    assert!(
        cut.size.unwrap()[0] < whole.size.unwrap()[0]
            || cut.size.unwrap()[1] < whole.size.unwrap()[1]
    );
    // A box all of whose types a driver reaches has them where the
    // whole map does.
    for slice in [user, admin] {
        assert_eq!(slice.levels["core"].parts, map.levels["core"].parts);
        assert_eq!(slice.levels["core"].size, map.levels["core"].size);
    }
    // The lines are those between what is left.
    for slice in &map.slices {
        let there: BTreeSet<&String> = slice
            .levels
            .values()
            .flat_map(|level| level.parts.keys())
            .chain(&slice.top.left)
            .chain(&slice.top.right)
            .chain([&slice.top.center])
            .collect();
        let lines = slice
            .levels
            .values()
            .flat_map(|level| &level.lines)
            .chain(&slice.top.lines);
        for line in lines {
            assert!(
                there.contains(&line.from),
                "{}: {}",
                slice.driver,
                line.from
            );
            assert!(there.contains(&line.to), "{}: {}", slice.driver, line.to);
        }
    }
}

#[test]
fn what_those_on_the_left_come_in_at_sits_in_the_left_column() {
    // The person placed the screen, where the user comes in, at the far
    // end of the first row.
    let far = DRIVEN
        .replace(r#""ui": [60, 80]"#, r#""ui": [700, 80]"#)
        .replace(r#""util": [700, 80]"#, r#""util": [60, 80]"#);
    let map = generated(&far, &driven());
    let at = |level: &Level, id: &str| level.parts[id];
    // Drawn whole, each driver's way in is in the left column, in the
    // drivers' order, and every place is still taken once.
    let whole = &map.levels["app"];
    assert_eq!(at(whole, "ui"), [60, 80]);
    assert_eq!(at(whole, "tool"), [60, 280]);
    assert_eq!(
        whole.parts.values().copied().collect::<BTreeSet<_>>(),
        [[60, 80], [380, 80], [700, 80], [60, 280], [380, 280]].into()
    );
    // So it is in each driver's slice, closed up over what it leaves out.
    assert_eq!(at(&slice(&map, "user").levels["app"], "ui"), [60, 80]);
    // The admin's slice shows the screen too, as an end: there the tool
    // is first, and the rest keep the places of the first row and the
    // start of the next.
    let admin = &slice(&map, "admin").levels["app"];
    assert_eq!(at(admin, "tool"), [60, 80]);
    assert_eq!(
        admin.parts.values().copied().collect::<BTreeSet<_>>(),
        [[60, 80], [380, 80], [700, 80], [60, 280]].into()
    );
}

#[test]
fn a_driver_a_level_places_on_another_side_pulls_nothing_to_the_left() {
    let above = DRIVEN
        .replace(r#""ui": [60, 80]"#, r#""ui": [700, 80]"#)
        .replace(r#""util": [700, 80]"#, r#""util": [60, 80]"#)
        .replace(r#""user": ["left", 80]"#, r#""user": ["top", 700]"#);
    let map = generated(&above, &driven());
    // The admin's way in is the only one, so it is first.
    assert_eq!(map.levels["app"].parts["tool"], [60, 80]);
}

#[test]
fn the_types_of_a_slice_sit_toward_the_boxes_where_the_slice_places_them() {
    // A desk, whose front holds its back, which holds the stock's shelf,
    // and a spare nothing names; a door, which opens by the desk's
    // function of no type; and an attic nothing comes to.
    let mut desk = File::new(
        "src/desk.rs",
        "pub struct Front {\n    \
             back: Back,\n\
         }\n\
         impl Front {\n    \
             pub fn go() {}\n\
         }\n\
         pub struct Back {\n    \
             shelf: Shelf,\n\
         }\n\
         pub struct Spare {}\n\
         pub fn enter() {\n    \
             Front::go();\n\
         }",
    );
    desk.define(&rust("desk/Front#"), kind::STRUCT, 0, "Front", (0, 2));
    desk.define(&rust("desk/Front#back."), kind::FIELD, 1, "back", (1, 1));
    desk.refer(&rust("desk/Back#"), 1, "Back");
    desk.define(
        &rust("desk/impl#[Front]go()."),
        kind::METHOD,
        4,
        "go",
        (4, 4),
    );
    desk.define(&rust("desk/Back#"), kind::STRUCT, 6, "Back", (6, 8));
    desk.define(&rust("desk/Back#shelf."), kind::FIELD, 7, "shelf", (7, 7));
    desk.refer(&rust("stock/Shelf#"), 7, "Shelf");
    desk.define(&rust("desk/Spare#"), kind::STRUCT, 9, "Spare", (9, 9));
    desk.define(
        &rust("desk/enter()."),
        kind::FUNCTION,
        10,
        "enter",
        (10, 12),
    );
    desk.refer(&rust("desk/impl#[Front]go()."), 11, "go");
    let mut stock = File::new("src/stock.rs", "pub struct Shelf {}");
    stock.define(&rust("stock/Shelf#"), kind::STRUCT, 0, "Shelf", (0, 0));
    let mut door = File::new(
        "src/door.rs",
        "pub struct Door {}\n\
         impl Door {\n    \
             pub fn open(&self) {\n        \
                 enter();\n    \
             }\n\
         }",
    );
    door.define(&rust("door/Door#"), kind::STRUCT, 0, "Door", (0, 0));
    door.define(
        &rust("door/impl#[Door]open()."),
        kind::METHOD,
        2,
        "open",
        (2, 4),
    );
    door.refer(&rust("desk/enter()."), 3, "enter");
    let mut attic = File::new("src/attic.rs", "pub struct Dust {}");
    attic.define(&rust("attic/Dust#"), kind::STRUCT, 0, "Dust", (0, 0));
    let vocabulary = r#"{
      "nodes": {
        "app": { "name": "App", "lines": "hand" },
        "user": { "name": "User", "kind": "outside", "lines": "hand" },
        "door": { "name": "Door", "lines": "hand", "files": ["src/door.rs"] },
        "attic": { "name": "Attic", "lines": "hand", "files": ["src/attic.rs"] },
        "desk": { "name": "Desk", "lines": "hand", "files": ["src/desk.rs"] },
        "stock": { "name": "Stock", "lines": "hand", "files": ["src/stock.rs"] }
      },
      "top": { "center": "app", "drivers": ["user"], "lines": [{ "from": "user", "to": "app" }] },
      "levels": {
        "app": {
          "box": [0, 0, 760, 420],
          "outer": { "user": ["left", 80] },
          "parts": { "door": [60, 80], "attic": [380, 80], "desk": [60, 280], "stock": [380, 280] },
          "lines": [{ "from": "user", "to": "door" }]
        }
      }
    }"#;
    let map = generated(vocabulary, &index(&[desk, stock, door, attic]));
    let x = |level: &Level, name: &str| level.parts[&format!("app/desk/{name}")][0];
    // Drawn whole, the stock is right of the desk: the back, which names
    // it, sits right of the front.
    let whole = &map.levels["desk"];
    assert_eq!(whole.parts.len(), 3);
    assert!(x(whole, "Front") < x(whole, "Back"));
    // The user's slice leaves the attic out, and the spare: its boxes
    // close up, the desk beside the door and the stock below, left of
    // it, and the desk's two types, placed alone, sit toward that.
    let user = slice(&map, "user");
    assert_eq!(shown_in(user, "app"), ["desk", "door", "stock"]);
    let cut = &user.levels["desk"];
    assert_eq!(shown_in(user, "desk"), ["app/desk/Back", "app/desk/Front"]);
    assert!(x(cut, "Back") < x(cut, "Front"));
}

/// The app of [`driven`] with the screen and the core inside one box,
/// `inner`, which the user comes in at by `way_in`, and whose level has
/// the lines `inside`, and shows `beside` its box what they reach; the
/// line to the database leaves `inner`.
fn grouped_drivers(way_in: &str, beside: &str, inside: &str) -> String {
    format!(
        r#"{{
          "nodes": {{
            "app": {{ "name": "App", "lines": "hand" }},
            "user": {{ "name": "User", "kind": "outside", "lines": "hand" }},
            "db": {{ "name": "Database", "kind": "outside", "lines": "hand" }},
            "inner": {{ "name": "Inner", "lines": "hand" }},
            "ui": {{ "name": "Screen", "lines": "hand", "files": ["src/ui.rs"] }},
            "core": {{ "name": "Core", "lines": "hand", "files": ["src/core.rs"] }},
            "util": {{ "name": "Helpers", "lines": "hand", "files": ["src/util.rs"] }}
          }},
          "top": {{ "center": "app", "drivers": ["user"], "right": ["db"],
                   "lines": [{{ "from": "user", "to": "app" }}, {{ "from": "app", "to": "db" }}] }},
          "levels": {{
            "app": {{
              "box": [0, 0, 760, 220],
              "outer": {{ "user": ["left", 80], "db": ["right", 80] }},
              "parts": {{ "inner": [60, 80], "util": [380, 80] }},
              "lines": [{{ "from": "user", "to": {way_in} }}, {{ "from": "inner", "to": "db" }}]
            }},
            "inner": {{
              "box": [0, 0, 760, 220],
              "outer": {{ {beside} }},
              "parts": {{ "ui": [60, 80], "core": [380, 80] }},
              "lines": [{inside}]
            }}
          }}
        }}"#
    )
}

#[test]
fn a_line_that_leaves_a_box_of_boxes_is_the_parts_the_level_inside_draws_it_on_from() {
    let reaches_db = |way_in: &str, beside: &str, inside: &str| {
        let map = generated(&grouped_drivers(way_in, beside, inside), &driven());
        let user = slice(&map, "user");
        // Whichever way, the code leads from the screen to the core.
        assert_eq!(shown_in(user, "inner"), ["core", "ui"]);
        user.top.right == ["db"]
    };
    // The user comes in at the screen alone: the line that leaves the
    // box around it is no part's, so nothing the user reaches starts it.
    assert!(!reaches_db(
        r#""inner""#,
        r#""user": ["left", 0]"#,
        r#"{ "from": "user", "to": "ui" }"#
    ));
    // Drawn on from the core, it is the core's, which the code comes to.
    assert!(reaches_db(
        r#""inner""#,
        r#""user": ["left", 0], "db": ["left", 0]"#,
        r#"{ "from": "user", "to": "ui" }, { "from": "core", "to": "db" }"#
    ));
    // And a user who comes in at all of the box starts all its lines.
    assert!(reaches_db(r#""inner""#, "", ""));
}

#[test]
fn the_types_of_a_node_no_level_places_have_no_level_and_are_found_from_what_uses_them() {
    // The box `inner` opens on boxes, and owns the screen's code too, as
    // what those share: a node of its own, which no level places, owns
    // that.
    let vocabulary = r#"{
      "nodes": {
        "app": { "name": "App", "lines": "hand" },
        "admin": { "name": "Admin", "kind": "outside", "lines": "hand" },
        "tool": { "name": "Tool", "lines": "hand", "files": ["src/tool.rs"] },
        "inner": { "name": "Inner", "lines": "hand" },
        "inner:code": { "name": "inner:code", "lines": "hand", "files": ["src/ui.rs"] },
        "core": { "name": "Core", "lines": "hand", "files": ["src/core.rs"] },
        "util": { "name": "Helpers", "lines": "hand", "files": ["src/util.rs"] }
      },
      "top": { "center": "app", "drivers": ["admin"], "lines": [{ "from": "admin", "to": "app" }] },
      "levels": {
        "app": {
          "box": [0, 0, 760, 220],
          "outer": { "admin": ["left", 80] },
          "parts": { "tool": [60, 80], "inner": [380, 80] },
          "lines": [{ "from": "admin", "to": "tool" }]
        },
        "inner": { "box": [0, 0, 760, 220], "parts": { "core": [60, 80], "util": [380, 80] } }
      }
    }"#;
    let map = generated(vocabulary, &driven());
    // The view is that node's, and what uses it tells of it: the tool,
    // which draws it.
    let view = &map.types["app/ui/View"];
    assert_eq!(view.owner, "inner:code");
    assert_eq!(
        view.functions[0].uses[0].node.as_deref(),
        Some("app/tool/Tool")
    );
    // No level shows it: the node opens on none, and the box it stands
    // for keeps its level of boxes.
    let placed = |levels: &BTreeMap<String, Level>| {
        levels
            .values()
            .any(|level| level.parts.contains_key("app/ui/View"))
    };
    assert!(!map.levels.contains_key("inner:code"));
    assert_eq!(map.levels["inner"].size, None);
    assert!(!placed(&map.levels));
    // The admin's walk goes on through it all the same, to the core it
    // works by and, through the helper it calls, to the type that names;
    // the slice counts the types it places, and not the view.
    let admin = slice(&map, "admin");
    assert!(!placed(&admin.levels));
    assert_eq!(shown_in(admin, "inner"), ["core", "util"]);
    assert_eq!(shown_in(admin, "util"), ["app/util/Aux"]);
    assert_eq!((admin.boxes, admin.types), (4, 4));
    assert_eq!(
        admin.own,
        [
            "app/core/Core",
            "app/core/Data",
            "app/tool/Tool",
            "app/util/Aux"
        ]
    );
}

/// A package of TypeScript, as scip-typescript writes it, whose functions
/// are all constants: a log, with the one that changes its head and one
/// that calls it, on one line; and a kernel, which calls the second.
fn ts_shop() -> Index {
    let ts = |path: &str| format!("scip-typescript npm shop 1.0.0 src/{path}");
    let mut store = File::new(
        "src/log/store.ts",
        "export interface Log {\n  head: number;\n}\n\
         export const append = (log: Log): void => {\n  log.head += 1;\n};\n\
         export const bump = (log: Log): void => append(log);",
    );
    store.define(
        &ts("log/`store.ts`/Log#"),
        kind::INTERFACE,
        0,
        "Log",
        (0, 2),
    );
    // The index gives the lines it spans to a function, not to a property.
    store.refer_as(&ts("log/`store.ts`/Log#head."), 1, "head", role::DEFINITION);
    store.symbols.push(SymbolInformation {
        symbol: ts("log/`store.ts`/Log#head."),
        kind: kind::PROPERTY,
        ..SymbolInformation::default()
    });
    store.define(
        &ts("log/`store.ts`/append."),
        kind::CONSTANT,
        3,
        "append",
        (3, 5),
    );
    store.refer(&ts("log/`store.ts`/Log#head."), 4, "head");
    store.define(
        &ts("log/`store.ts`/bump."),
        kind::CONSTANT,
        6,
        "bump",
        (6, 6),
    );
    store.refer(&ts("log/`store.ts`/append."), 6, "append(");
    let mut kernel = File::new(
        "src/kernel/kernel.ts",
        "export const run = (log: Log): void => {\n  bump(log);\n};",
    );
    kernel.define(
        &ts("kernel/`kernel.ts`/run."),
        kind::CONSTANT,
        0,
        "run",
        (0, 2),
    );
    kernel.refer(&ts("log/`store.ts`/bump."), 1, "bump");
    index(&[store, kernel])
}

#[test]
fn a_constant_whose_value_is_a_function_is_a_function_of_no_type() {
    let vocabulary = r#"{
      "nodes": {
        "shop": { "name": "Shop", "lines": "hand" },
        "staff": { "name": "Staff", "kind": "outside", "lines": "hand" },
        "kernel": { "name": "Kernel", "lines": "hand", "files": ["src/kernel"] },
        "log": { "name": "Log", "lines": "hand", "files": ["src/log"] }
      },
      "top": { "center": "shop", "drivers": ["staff"], "lines": [{ "from": "staff", "to": "shop" }] },
      "levels": { "shop": {
        "box": [0, 0, 600, 400], "outer": { "staff": ["left", 0] },
        "parts": { "kernel": [0, 0], "log": [300, 0] },
        "lines": [{ "from": "staff", "to": "kernel" }]
      } }
    }"#;
    let map = generated(vocabulary, &ts_shop());
    // The staff come in at the kernel, which has no type, only a
    // constant: a function of its box, which the walk goes on from,
    // through the log's two, the one that calls and the one that writes,
    // to the type the log keeps.
    let staff = slice(&map, "staff");
    assert_eq!(shown_in(staff, "shop"), ["kernel", "log"]);
    assert_eq!(shown_in(staff, "log"), ["shop/src/log/store.ts/Log"]);
    // The write is told of the constant it is in, as of a function.
    let head = &map.types["shop/src/log/store.ts/Log"].fields[0];
    assert_eq!(head.uses[0].within, "append");
    assert!(head.uses[0].writes);
}
