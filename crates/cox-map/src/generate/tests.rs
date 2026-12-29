//! What is generated from small indexes, built here as an indexer would
//! write them, each file's text in it, and boxes placed here.

mod bindings;
mod functions;
mod routes;
mod written;

use std::collections::{BTreeMap, BTreeSet};

use prost::Message;

use super::text::{doc_of, sig_of};
use super::*;
use crate::boxes::{Effect, Outer, Side};
use crate::generated::{CallKind, Generated, Slice};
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

/// A part of the project that owns `files`.
fn part(files: &[&str]) -> boxes::Node {
    boxes::Node {
        outside: false,
        files: ids(files),
    }
}

/// A person or a system around the project.
fn outside() -> boxes::Node {
    boxes::Node {
        outside: true,
        files: Vec::new(),
    }
}

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

/// `items`, each by its id.
fn by_id<T: Clone>(items: &[(&str, T)]) -> BTreeMap<String, T> {
    let items = items.iter();
    items
        .map(|(id, item)| ((*id).to_owned(), item.clone()))
        .collect()
}

/// A line from `from` to `to`.
fn line(from: &str, to: &str) -> boxes::Line {
    boxes::Line {
        from: from.to_owned(),
        to: to.to_owned(),
        both: false,
        mutual: false,
        effect: None,
    }
}

/// A line from `from` to `to`, drawn both ways.
fn both(from: &str, to: &str) -> boxes::Line {
    boxes::Line {
        both: true,
        mutual: false,
        ..line(from, to)
    }
}

/// A line from `from` to `to` that does what cannot be taken back.
fn for_good(from: &str, to: &str) -> boxes::Line {
    boxes::Line {
        effect: Some(Effect::Irreversible),
        ..line(from, to)
    }
}

/// Left of a level's box, `along` it.
fn left(along: i32) -> Outer {
    Outer(Side::Left, along)
}

/// Right of a level's box, `along` it.
fn right(along: i32) -> Outer {
    Outer(Side::Right, along)
}

/// A level whose box is at `area`, with `parts` inside it, `outer`
/// beside it, and `lines`.
fn level(
    area: [i32; 4],
    outer: &[(&str, Outer)],
    parts: &[(&str, [i32; 2])],
    lines: &[boxes::Line],
) -> boxes::Level {
    boxes::Level {
        area,
        outer: by_id(outer),
        parts: by_id(parts),
        lines: lines.to_vec(),
    }
}

/// A top with `center` in the middle, those of `left` on its left, none
/// of them a driver, and `lines`.
fn top(center: &str, left: &[&str], lines: &[boxes::Line]) -> boxes::Top {
    boxes::Top {
        center: center.to_owned(),
        drivers: Vec::new(),
        left: ids(left),
        right: Vec::new(),
        lines: lines.to_vec(),
    }
}

/// [`app`], as boxes: each owns files, the glue those of a folder, and
/// one a file the index does not have.
fn app_boxes() -> Boxes {
    Boxes {
        nodes: by_id(&[
            ("app", part(&[])),
            ("user", outside()),
            ("server", part(&["src/server.rs"])),
            ("store", part(&["src/store.rs"])),
            ("glue", part(&["src/server"])),
            ("gone", part(&["src/gone.rs"])),
        ]),
        top: top("app", &["user"], &[line("user", "app")]),
        levels: by_id(&[(
            "app",
            level(
                [-400, -260, 800, 520],
                &[("user", left(0))],
                &[
                    ("server", [-350, -200]),
                    ("store", [100, -200]),
                    ("glue", [-350, 100]),
                    ("gone", [100, 100]),
                ],
                &[both("user", "server")],
            ),
        )]),
        shared: BTreeMap::new(),
    }
}

/// What is generated of `boxes` and `index`, as a map with nothing else
/// on it.
fn generated(boxes: &Boxes, index: &Index) -> Generated {
    generated_from(boxes, index, "")
}

/// The same, with the files of `boxes` from the folder `files_from`.
fn generated_from(boxes: &Boxes, index: &Index, files_from: &str) -> Generated {
    let found = generate(index, boxes, files_from);
    Generated {
        says: String::new(),
        places: BTreeMap::new(),
        nodes: found.nodes,
        top: Top {
            center: String::new(),
            drivers: Vec::new(),
            left: Vec::new(),
            rows: BTreeMap::new(),
            right: Vec::new(),
            lines: Vec::new(),
        },
        levels: found.levels,
        types: found.types,
        functions: found.functions,
        drift: Vec::new(),
        grain: Vec::new(),
        files: BTreeMap::new(),
        slices: found.slices,
        states: Vec::new(),
        shared: found.shared,
    }
}

/// Boxes with one level, inside `center`, at `area`, of `parts`, each
/// with the files it owns and where it sits.
fn one_level(center: &str, area: [i32; 4], parts: &[(&str, &[&str], [i32; 2])]) -> Boxes {
    let mut nodes = by_id(&[(center, part(&[]))]);
    let mut placed = Vec::new();
    for &(id, files, at) in parts {
        nodes.insert(id.to_owned(), part(files));
        placed.push((id, at));
    }
    Boxes {
        nodes,
        top: top(center, &[], &[]),
        levels: by_id(&[(center, level(area, &[], &placed, &[]))]),
        shared: BTreeMap::new(),
    }
}

/// Boxes in no level: `app`, and each of `parts` with the files it owns.
fn in_no_level(parts: &[(&str, &[&str])]) -> Boxes {
    let mut boxes = one_level("app", [0, 0, 0, 0], &[]);
    boxes.levels.clear();
    for &(id, files) in parts {
        boxes.nodes.insert(id.to_owned(), part(files));
    }
    boxes
}

#[test]
fn a_library_target_rust_analyzer_names_is_no_module_another_is() {
    let boxes = one_level("app", [0, 0, 400, 300], &[("all", &["src"], [0, 0])]);
    let types = |symbols: &[&str]| -> Vec<String> {
        let mut file = File::new("src/lib.rs", "pub struct Thing;\n");
        for symbol in symbols {
            file.define(&rust(symbol), kind::STRUCT, 0, "Thing", (0, 0));
        }
        // A function of an `extern` block, which no release names a
        // target of.
        file.define(&rust("dlopen()."), kind::FUNCTION, 0, "Thing", (0, 0));
        generated(&boxes, &index(&[file]))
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
    let map = generated(&app_boxes(), &app());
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
fn uses_and_calls_tell_where_a_member_is_named_and_written() {
    let map = generated(&app_boxes(), &app());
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
    let map = generated(&app_boxes(), &app());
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

fn line_ends(map: &Generated, level: &str) -> Vec<(String, String, bool)> {
    map.levels[level]
        .lines
        .iter()
        .map(|line| (line.from.clone(), line.to.clone(), line.weak))
        .collect()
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
/// a user, an admin and a mail service: the user's line goes to the
/// server, which mails what cannot be taken back; the admin's to the
/// group. The group's level shows beside it what `outer` says, and has
/// `lines`.
fn people(outer: &[(&str, Outer)], lines: &[boxes::Line]) -> Boxes {
    Boxes {
        nodes: by_id(&[
            ("app", part(&[])),
            ("user", outside()),
            ("admin", outside()),
            ("mail", outside()),
            ("server", part(&["src/server.rs"])),
            ("group", part(&[])),
            ("store", part(&["src/store.rs"])),
        ]),
        top: boxes::Top {
            right: ids(&["mail"]),
            ..top(
                "app",
                &["user", "admin"],
                &[
                    both("user", "app"),
                    line("admin", "app"),
                    for_good("app", "mail"),
                ],
            )
        },
        levels: by_id(&[
            (
                "app",
                level(
                    [0, 0, 800, 500],
                    &[("user", left(0)), ("admin", left(200)), ("mail", right(0))],
                    &[("server", [0, 0]), ("group", [300, 0])],
                    &[
                        both("user", "server"),
                        line("admin", "group"),
                        for_good("server", "mail"),
                    ],
                ),
            ),
            (
                "group",
                level([0, 0, 800, 500], outer, &[("store", [300, 0])], lines),
            ),
        ]),
        shared: BTreeMap::new(),
    }
}

#[test]
fn a_level_that_says_nothing_beside_its_box_opens_where_the_box_sits_above() {
    let (boxes, index) = (people(&[], &[]), app());
    let told = super::syntax::read(&index);
    let code = Code::read(&index, &told);
    let placed = layout::place(&Map::new(&code, &boxes, ""));
    let level = &placed.levels["group"];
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
}

#[test]
fn a_box_opened_keeps_the_lines_a_person_drew_to_it() {
    let project = app();
    let map = generated(&people(&[], &[]), &project);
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
        &people(&[("admin", left(0))], &[line("admin", "store")]),
        &project,
    );
    assert_eq!(line_ways(&map, "store"), [("admin", "store", false)]);
}

#[test]
fn the_same_index_and_boxes_give_the_same_bytes() {
    let project = app();
    let first = serde_json::to_vec(&generated(&app_boxes(), &project)).unwrap();
    assert_eq!(
        serde_json::to_vec(&generated(&app_boxes(), &project)).unwrap(),
        first
    );
    // Nor does the order the indexer wrote its files in matter.
    let mut index = app();
    index.documents.reverse();
    assert_eq!(
        serde_json::to_vec(&generated(&app_boxes(), &index)).unwrap(),
        first
    );
}

#[test]
fn the_outline_is_the_map_without_its_types_details() {
    let map = generated(&app_boxes(), &app());
    let mut whole = serde_json::to_value(&map).unwrap();
    for ty in whole["types"].as_object_mut().unwrap().values_mut() {
        for detail in ["doc", "fields", "functions", "uses"] {
            assert!(ty.as_object_mut().unwrap().remove(detail).is_some());
        }
    }
    assert_eq!(serde_json::to_value(map.outline()).unwrap(), whole);
    let driven = generated(&driven_boxes(), &driven());
    assert!(serde_json::to_value(driven.outline()).unwrap()["slices"].is_array());
}

/// Something found on the server, of the kind `kind`.
fn found_of<K>(id: &str, kind: K) -> crate::generated::found::Finding<K> {
    crate::generated::found::Finding {
        id: id.to_owned(),
        kind,
        nodes: vec!["server".to_owned()],
        text: "Told".to_owned(),
        at: Vec::new(),
    }
}

/// What a page is told of something found on the server, whose kind
/// tells `kind`.
fn told_of(id: &str, kind: serde_json::Value) -> serde_json::Value {
    let mut found = kind;
    found["id"] = id.into();
    found["nodes"] = serde_json::json!(["server"]);
    found["text"] = "Told".into();
    found
}

#[test]
fn a_page_is_told_each_kind_of_drift_with_its_own_fields() {
    use crate::generated::found::{Counted, DriftKind, Responsibility, Site};
    let counted = |name: &str, count| Counted {
        name: name.to_owned(),
        count,
    };
    let mut map = generated(&app_boxes(), &app());
    let mut spec = found_of("spec:rule:component.server", DriftKind::Spec);
    spec.at.push(Site {
        file: ".ael/system.k".to_owned(),
        line: 3,
        within: String::new(),
    });
    let unmapped = DriftKind::UnmappedSubmodule {
        modules: vec![counted("app/util", 2)],
    };
    let mixed = DriftKind::MixedModules {
        trees: vec![counted("app/a", 3), counted("app/b", 1)],
    };
    let unsplit = DriftKind::UnsplitSubmodules {
        responsibilities: vec![Responsibility {
            lead: "Turn".to_owned(),
            modules: vec![counted("app/a", 5)],
            types: 3,
            functions: 2,
            callers: vec!["store".to_owned()],
            uses: Vec::new(),
        }],
    };
    let undeclared = DriftKind::UndeclaredDependency {
        from: "server".to_owned(),
        to: "store".to_owned(),
        times: 5,
        files: 2,
        first: "Store".to_owned(),
    };
    map.drift = vec![
        spec,
        found_of("unmapped-submodule:server", unmapped),
        found_of("mixed-modules:server", mixed),
        found_of("unsplit-submodules:server", unsplit),
        found_of("undeclared-dependency:server->store", undeclared),
    ];

    let told = serde_json::to_value(map.outline()).unwrap();
    let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
    let mut spec = told_of("spec:rule:component.server", json(r#"{ "kind": "spec" }"#));
    spec["at"] = json(r#"[{ "file": ".ael/system.k", "line": 3 }]"#);
    let unmapped = r#"{ "kind": "unmapped-submodule",
        "modules": [{ "name": "app/util", "count": 2 }] }"#;
    let mixed = r#"{ "kind": "mixed-modules",
        "trees": [{ "name": "app/a", "count": 3 }, { "name": "app/b", "count": 1 }] }"#;
    let unsplit = r#"{ "kind": "unsplit-submodules", "responsibilities": [{ "lead": "Turn",
        "modules": [{ "name": "app/a", "count": 5 }], "types": 3, "functions": 2, "callers": ["store"] }] }"#;
    let undeclared = r#"{ "kind": "undeclared-dependency", "from": "server", "to": "store",
        "times": 5, "files": 2, "first": "Store" }"#;
    assert_eq!(
        told["drift"],
        serde_json::json!([
            spec,
            told_of("unmapped-submodule:server", json(unmapped)),
            told_of("mixed-modules:server", json(mixed)),
            told_of("unsplit-submodules:server", json(unsplit)),
            told_of("undeclared-dependency:server->store", json(undeclared)),
        ])
    );
    assert_eq!(told["grain"], serde_json::json!([]));
}

#[test]
fn a_page_is_told_the_grain_of_the_code_apart_from_the_drift() {
    use crate::generated::found::{Crowding, GrainKind};
    let mut map = generated(&app_boxes(), &app());
    let named = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    let crowded = GrainKind::CrowdedLevel {
        parts: 18,
        crowding: vec![
            Crowding::Ring {
                parts: named(&["a", "b"]),
            },
            Crowding::Lateral {
                lines: 40,
                among: 17,
                shared: named(&["c"]),
            },
            Crowding::Groups {
                groups: vec![named(&["a"]), named(&["b"])],
            },
        ],
    };
    let mixed = GrainKind::MixedResponsibilities {
        module: "app/server".to_owned(),
        responsibilities: Vec::new(),
    };
    map.grain = vec![
        found_of("crowded-level:server", crowded),
        found_of("mixed-responsibilities:server", mixed),
    ];

    let told = serde_json::to_value(map.outline()).unwrap();
    assert_eq!(told["drift"], serde_json::json!([]));
    let crowded = serde_json::json!({ "kind": "crowded-level", "parts": 18, "crowding": [
        { "how": "ring", "parts": ["a", "b"] },
        { "how": "lateral", "lines": 40, "among": 17, "shared": ["c"] },
        { "how": "groups", "groups": [["a"], ["b"]] },
    ] });
    let mixed = serde_json::json!({
        "kind": "mixed-responsibilities", "module": "app/server", "responsibilities": [],
    });
    assert_eq!(
        told["grain"],
        serde_json::json!([
            told_of("crowded-level:server", crowded),
            told_of("mixed-responsibilities:server", mixed),
        ])
    );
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
    let map = generated(&app_boxes(), &index(&[server, store]));

    let detail = map.detail("app/server/Server").unwrap();
    assert_eq!(
        detail.card,
        crate::generated::Card::Type(&map.types["app/server/Server"])
    );
    // Its own field tells what it names itself.
    let named: Vec<(&str, &[String])> = detail.to.into_iter().collect();
    assert_eq!(
        named,
        [("app/store/Store.inner", &["app/store/Inner".to_owned()][..])]
    );
    assert!(map.detail("app/store/Store").unwrap().to.is_empty());
    assert_eq!(map.detail("app/server/Nothing"), None);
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

/// [`go_package`], as boxes that own a file of the package each, and
/// `web`, which owns a folder the code does not have.
fn go_boxes() -> Boxes {
    one_level(
        "m",
        [0, 0, 600, 400],
        &[
            ("pkg", &["pkg/a.go"], [0, 0]),
            ("bee", &["pkg/b.go"], [300, 0]),
            ("web", &["web"], [0, 200]),
        ],
    )
}

#[test]
fn a_box_can_own_files_where_a_package_is_the_smallest_module() {
    let map = generated(&go_boxes(), &go_package(""));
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
fn a_repositorys_boxes_own_files_from_the_repositorys_folder() {
    // The project's index has the repository's files under its folder;
    // the repository's map names them from the repository's.
    let index = go_package("directories/m/");
    let boxes = go_boxes();
    let map = generated_from(&boxes, &index, "directories/m/");
    assert_eq!(map.types["example.com/m/pkg/B"].owner, "bee");
    // The file a type is in is the project's, by its path from its
    // folder, as what changed in it is.
    assert_eq!(
        map.types["example.com/m/pkg/B"].file,
        "directories/m/pkg/b.go"
    );
    // From the project's folder, the boxes own no file there is: none
    // owns the package's types, so the map has none.
    let map = generated_from(&boxes, &index, "");
    assert_eq!(map.types, BTreeMap::new());
    // Nor is a file of another folder owned from the repository's.
    let index = go_package("directories/other/");
    let map = generated_from(&boxes, &index, "directories/m/");
    assert_eq!(map.types, BTreeMap::new());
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
    assert_eq!(sig_of(Some(&info), &[], 0, 200), "pub fn run(&mut self)");
    assert_eq!(
        sig_of(None, &["  fn  a() {".to_owned()], 0, 200),
        "fn a() {"
    );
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
    let boxes = in_no_level(&[("x", &["src/x.rs"]), ("shop", &["shop"])]);
    let map = generated(&boxes, &index(&[x, t]));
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
    let boxes = one_level(
        "app",
        [0, 0, 800, 500],
        &[
            ("server", &["src/server.rs"], [0, 0]),
            ("store", &["src/store.rs"], [300, 0]),
            ("web", &["web"], [0, 200]),
        ],
    );
    let map = generated(&boxes, &index(&[server, store, main, log]));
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
    let boxes = in_no_level(&[("a", &["src/a.rs"])]);
    let map = generated(&boxes, &index(&[a]));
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
    let boxes = in_no_level(&[("a", &["src/a.rs"])]);
    let one = serde_json::to_vec(&generated(&boxes, &index(&[file("A"), file("B")]))).unwrap();
    let other = serde_json::to_vec(&generated(&boxes, &index(&[file("B"), file("A")]))).unwrap();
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
    let boxes = one_level(
        "app",
        [-900, -300, 1800, 600],
        &[
            ("west", &["src/west.rs"], [-800, 0]),
            ("mid", &["src/mid.rs"], [0, 0]),
            ("east", &["src/east.rs"], [800, 0]),
        ],
    );
    let map = generated(&boxes, &project);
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
    assert_eq!(generated(&boxes, &project), map);
}

/// The x of the type of `mid` named `name`, inside `mid`'s level of `map`.
fn x_in_mid(map: &Generated, name: &str) -> i32 {
    map.levels["mid"].parts[&format!("app/mid/{name}")][0]
}

#[test]
fn types_sit_toward_a_box_where_coming_in_from_the_left_seats_it() {
    // `mid` is placed first, and `east` and `west` right of it, in that
    // order; the user, left of the top, comes in at `east`.
    let mut boxes = one_level(
        "app",
        [-100, -300, 2000, 600],
        &[
            ("mid", &["src/mid.rs"], [0, 0]),
            ("east", &["src/east.rs"], [800, 0]),
            ("west", &["src/west.rs"], [1600, 0]),
        ],
    );
    boxes.nodes.insert("user".to_owned(), outside());
    boxes.top = top("app", &["user"], &[line("user", "app")]);
    let app = boxes.levels.get_mut("app").unwrap();
    app.outer = by_id(&[("user", left(0))]);
    app.lines = vec![line("user", "east")];
    let map = generated(&boxes, &sides());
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
/// and `east`; the group's level shows `beside` it, and has `lines`.
fn sides_grouped(beside: &[(&str, Outer)], lines: &[boxes::Line]) -> Boxes {
    let mut boxes = one_level(
        "app",
        [-100, -300, 1400, 600],
        &[
            ("west", &["src/west.rs"], [0, 0]),
            ("group", &[], [400, 0]),
            ("east", &["src/east.rs"], [800, 0]),
        ],
    );
    boxes.nodes.insert("mid".to_owned(), part(&["src/mid.rs"]));
    let group = level([0, 0, 600, 400], beside, &[("mid", [100, 100])], lines);
    boxes.levels.insert("group".to_owned(), group);
    boxes
}

#[test]
fn types_in_a_level_that_places_nothing_around_it_sit_toward_the_boxes_above() {
    // The group's level places nothing around its box: the level above
    // stays around it, `west` left of where the group sits there and
    // `east` right of it, and the types of `mid` are wired to them, and
    // sit toward them.
    let map = generated(&sides_grouped(&[], &[]), &sides());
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
        &sides_grouped(&[("east", left(0))], &[line("mid", "east")]),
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

/// A box `mid`, which owns `src/mid.rs`, alone in the level of `app`.
fn mid() -> Boxes {
    one_level("app", [0, 0, 600, 400], &[("mid", &["src/mid.rs"], [0, 0])])
}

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
            super::layout::cards(&cards, &lines, &BTreeSet::new(), &BTreeMap::new(), [0, 0]);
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
        &mid(),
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
            &mid(),
            &holder_and(&["Zebra", "Mango", "Apple", "Lime", "Fig"])
        ),
        map
    );
}

#[test]
fn a_type_wired_to_nothing_leaves_those_wired_where_they_were() {
    use super::layout::{self, Card};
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
    let (_, alone) = layout::cards(&cards, &lines, &BTreeSet::new(), &around, [0, 0]);
    // However many come, wherever their names sort, until the level is
    // as wide as it grows.
    let mut cards = cards;
    for name in [
        "0", "Ca", "Zz", "1", "Ab", "Y", "2", "Fa", "X", "3", "W", "4",
    ] {
        cards.push(card(name));
        let (_, with) = layout::cards(&cards, &lines, &BTreeSet::new(), &around, [0, 0]);
        for id in wired {
            assert_eq!(with[id], alone[id], "{id} with {name}");
        }
    }
    // The cards' order does not matter.
    let forth = layout::cards(&cards, &lines, &BTreeSet::new(), &around, [0, 0]);
    cards.reverse();
    assert_eq!(
        layout::cards(&cards, &lines, &BTreeSet::new(), &around, [0, 0]),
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
    let map = generated(&mid(), &handlers());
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
    use super::layout::{self, Card};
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
    let (_, parts) = layout::cards(&cards, &lines, &weak, &around, [0, 0]);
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
    assert_eq!(
        layout::cards(&cards, &lines, &weak, &around, [0, 0]).1,
        parts
    );
}

#[test]
fn two_types_many_lines_end_on_each_keep_what_they_name_on_their_side() {
    use super::layout::{self, Card};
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
    let (_, parts) = layout::cards(&cards, &lines, &weak, &BTreeMap::new(), [0, 0]);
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
    let boxes = |file: &str| one_level("shop", [0, 0, 400, 300], &[("cart", &[file], [0, 0])]);
    let go = generated(
        &boxes(fixtures::GO_FILE.0),
        &with_text(fixtures::GO_INDEX, fixtures::GO_FILE),
    );
    let rust = generated(
        &boxes(fixtures::RUST_FILE.0),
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

/// [`driven`], as boxes: each owns a file, the user comes in at the
/// screen and the admin at the tool, and the core keeps the database.
fn driven_boxes() -> Boxes {
    Boxes {
        nodes: by_id(&[
            ("app", part(&[])),
            ("user", outside()),
            ("admin", outside()),
            ("db", outside()),
            ("ui", part(&["src/ui.rs"])),
            ("core", part(&["src/core.rs"])),
            ("util", part(&["src/util.rs"])),
            ("tool", part(&["src/tool.rs"])),
            ("extra", part(&["src/extra.rs"])),
        ]),
        top: boxes::Top {
            drivers: ids(&["user", "admin"]),
            right: ids(&["db"]),
            ..top(
                "app",
                &[],
                &[line("user", "app"), line("admin", "app"), both("app", "db")],
            )
        },
        levels: by_id(&[(
            "app",
            level(
                [0, 0, 1080, 420],
                &[("user", left(80)), ("admin", left(280)), ("db", right(180))],
                &[
                    ("ui", [60, 80]),
                    ("core", [380, 80]),
                    ("util", [700, 80]),
                    ("tool", [60, 280]),
                    ("extra", [380, 280]),
                ],
                &[
                    line("user", "ui"),
                    line("admin", "tool"),
                    both("core", "db"),
                ],
            ),
        )]),
        shared: BTreeMap::new(),
    }
}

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
    let map = generated(&driven_boxes(), &driven());
    assert_eq!(
        map.slices
            .iter()
            .map(|slice| slice.driver.as_str())
            .collect::<Vec<_>>(),
        ["user", "admin"]
    );

    // The user comes in at the screen, whose view the code leads on from:
    // to the core and what it holds, and, through the one helper the view
    // calls, which is shown beside it, to the type that names. The line a person drew from the core
    // is followed once the code comes there.
    let user = slice(&map, "user");
    assert_eq!(user.top.left, ["user"]);
    assert_eq!(user.top.drivers, ["user"]);
    assert_eq!(user.top.right, ["db"]);
    assert_eq!(shown_in(user, "app"), ["core", "ui", "util"]);
    assert_eq!(shown_in(user, "ui"), ["app/ui/View"]);
    assert_eq!(shown_in(user, "core"), ["app/core/Core", "app/core/Data"]);
    // Not the helper nothing calls, nor what it names, though in the box.
    assert_eq!(shown_in(user, "util"), ["app/util/Aux", "app/util::helper"]);
    assert_eq!(shown_in(&map.slices[0], "tool"), Vec::<&str>::new());
    assert_eq!(
        (user.boxes, user.types, user.functions, user.outside),
        (3, 4, 1, 1),
        "the screen, the core and the helpers; four types; a helper; the database"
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
    assert_eq!(user.own, ["app/util/Aux", "app/util::helper"]);
    assert_eq!(admin.own, ["app/tool/Tool"]);

    // The whole map is as it is with no drivers named.
    let mut undriven = driven_boxes();
    undriven.top.left = std::mem::take(&mut undriven.top.drivers);
    let whole = generated(&undriven, &driven());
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
    let mut turned = driven_boxes();
    let app = turned.levels.get_mut("app").unwrap();
    for line in turned.top.lines.iter_mut().chain(&mut app.lines) {
        if line.to == "db" {
            std::mem::swap(&mut line.from, &mut line.to);
        }
    }
    let map = generated(&turned, &driven());
    for driver in ["user", "admin"] {
        let slice = slice(&map, driver);
        assert!(slice.top.right.is_empty(), "{driver}");
        assert_eq!(slice.outside, 0, "{driver}");
    }
}

#[test]
fn the_types_of_a_slice_are_placed_alone_where_it_leaves_some_out() {
    let map = generated(&driven_boxes(), &driven());
    let (user, admin) = (slice(&map, "user"), slice(&map, "admin"));
    // Inside a box, what a driver reaches is laid out alone.
    let whole = &map.levels["util"];
    let cut = &user.levels["util"];
    assert_eq!(whole.parts.len(), 4);
    assert_eq!(cut.parts.len(), 2);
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
    let mut boxes = one_level(
        "app",
        [0, 0, 760, 420],
        &[
            ("door", &["src/door.rs"], [60, 80]),
            ("attic", &["src/attic.rs"], [380, 80]),
            ("desk", &["src/desk.rs"], [60, 280]),
            ("stock", &["src/stock.rs"], [380, 280]),
        ],
    );
    driven_by(&mut boxes, "user", 80, "door");
    let map = generated(&boxes, &index(&[desk, stock, door, attic]));
    let x = |level: &Level, name: &str| level.parts[&format!("app/desk{name}")][0];
    // Drawn whole, the stock is right of the desk: the back, which names
    // it, sits right of the function the door above opens by.
    let whole = &map.levels["desk"];
    assert_eq!(whole.parts.len(), 4);
    assert!(x(whole, "::enter") < x(whole, "/Back"));
    // The user's slice leaves the attic out, and the spare: its boxes
    // close up, the desk beside the door and the stock below, left of
    // it, and what of the desk is left, placed alone, sits toward that.
    let user = slice(&map, "user");
    assert_eq!(shown_in(user, "app"), ["desk", "door", "stock"]);
    let cut = &user.levels["desk"];
    assert_eq!(
        shown_in(user, "desk"),
        ["app/desk/Back", "app/desk/Front", "app/desk::enter"]
    );
    assert!(x(cut, "/Back") < x(cut, "/Front"));
}

/// Has `driver`, a node outside, drive `boxes`, left of the center's
/// level `along` its box: its line goes to the center, and on to
/// `way_in` there.
fn driven_by(boxes: &mut Boxes, driver: &str, along: i32, way_in: &str) {
    boxes.nodes.insert(driver.to_owned(), outside());
    boxes.top.drivers.push(driver.to_owned());
    boxes.top.lines.push(line(driver, &boxes.top.center));
    let center = boxes.levels.get_mut(&boxes.top.center).unwrap();
    center.outer.insert(driver.to_owned(), left(along));
    center.lines.push(line(driver, way_in));
}

/// The app of [`driven`] with the screen and the core inside one box,
/// `inner`, which the user comes in at, and whose level has the lines
/// `inside`, and shows `beside` its box what they reach; the line to the
/// database leaves `inner`.
fn grouped_drivers(beside: &[(&str, Outer)], inside: &[boxes::Line]) -> Boxes {
    let mut boxes = one_level(
        "app",
        [0, 0, 760, 220],
        &[
            ("inner", &[], [60, 80]),
            ("util", &["src/util.rs"], [380, 80]),
        ],
    );
    driven_by(&mut boxes, "user", 80, "inner");
    boxes.nodes.extend(by_id(&[
        ("db", outside()),
        ("ui", part(&["src/ui.rs"])),
        ("core", part(&["src/core.rs"])),
    ]));
    boxes.top.right = ids(&["db"]);
    boxes.top.lines.push(line("app", "db"));
    let app = boxes.levels.get_mut("app").unwrap();
    app.outer.insert("db".to_owned(), right(80));
    app.lines.push(line("inner", "db"));
    let inner = level(
        [0, 0, 760, 220],
        beside,
        &[("ui", [60, 80]), ("core", [380, 80])],
        inside,
    );
    boxes.levels.insert("inner".to_owned(), inner);
    boxes
}

#[test]
fn a_line_that_leaves_a_box_of_boxes_is_the_parts_the_level_inside_draws_it_on_from() {
    let reaches_db = |beside: &[(&str, Outer)], inside: &[boxes::Line]| {
        let map = generated(&grouped_drivers(beside, inside), &driven());
        let user = slice(&map, "user");
        // Whichever way, the code leads from the screen to the core.
        assert_eq!(shown_in(user, "inner"), ["core", "ui"]);
        user.top.right == ["db"]
    };
    // The user comes in at the screen alone: the line that leaves the
    // box around it is no part's, so nothing the user reaches starts it.
    assert!(!reaches_db(&[("user", left(0))], &[line("user", "ui")]));
    // Drawn on from the core, it is the core's, which the code comes to.
    assert!(reaches_db(
        &[("user", left(0)), ("db", left(0))],
        &[line("user", "ui"), line("core", "db")]
    ));
    // And a user who comes in at all of the box starts all its lines.
    assert!(reaches_db(&[], &[]));
}

#[test]
fn the_types_of_a_node_no_level_places_have_no_level_and_are_found_from_what_uses_them() {
    // The box `inner` opens on boxes, and owns the screen's code too, as
    // what those share: a node of its own, which no level places, owns
    // that.
    let mut boxes = one_level(
        "app",
        [0, 0, 760, 220],
        &[
            ("tool", &["src/tool.rs"], [60, 80]),
            ("inner", &[], [380, 80]),
        ],
    );
    driven_by(&mut boxes, "admin", 80, "tool");
    boxes.nodes.extend(by_id(&[
        ("inner:code", part(&["src/ui.rs"])),
        ("core", part(&["src/core.rs"])),
        ("util", part(&["src/util.rs"])),
    ]));
    let inner = level(
        [0, 0, 760, 220],
        &[],
        &[("core", [60, 80]), ("util", [380, 80])],
        &[],
    );
    boxes.levels.insert("inner".to_owned(), inner);
    let map = generated(&boxes, &driven());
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
    assert!(!map.levels.contains_key("inner"));
    assert!(!placed(&map.levels));
    // The admin's walk goes on through it all the same, to the core it
    // works by and, through the helper it calls, to the type that names;
    // the slice counts the types it places, and not the view.
    let admin = slice(&map, "admin");
    assert!(!placed(&admin.levels));
    assert_eq!(admin.levels["inner"].size, None);
    assert_eq!(shown_in(admin, "inner"), ["core", "util"]);
    assert_eq!(
        shown_in(admin, "util"),
        ["app/util/Aux", "app/util::helper"]
    );
    assert_eq!((admin.boxes, admin.types, admin.functions), (4, 4, 1));
    assert_eq!(
        admin.own,
        [
            "app/core/Core",
            "app/core/Data",
            "app/tool/Tool",
            "app/util/Aux",
            "app/util::helper"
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
    let mut boxes = one_level(
        "shop",
        [0, 0, 600, 400],
        &[
            ("kernel", &["src/kernel"], [0, 0]),
            ("log", &["src/log"], [300, 0]),
        ],
    );
    driven_by(&mut boxes, "staff", 0, "kernel");
    let map = generated(&boxes, &ts_shop());
    // The staff come in at the kernel, which has no type, only a
    // constant: a function, which its box opens on and the walk goes on
    // from, through the log's two, the one that calls and the one that
    // writes, to the type the log keeps.
    let staff = slice(&map, "staff");
    assert_eq!(shown_in(staff, "shop"), ["kernel", "log"]);
    assert_eq!(
        shown_in(staff, "kernel"),
        ["shop/src/kernel/kernel.ts::run"]
    );
    assert_eq!(
        shown_in(staff, "log"),
        [
            "shop/src/log/store.ts/Log",
            "shop/src/log/store.ts::append",
            "shop/src/log/store.ts::bump"
        ]
    );
    // The write is told of the constant it is in, as of a function.
    let head = &map.types["shop/src/log/store.ts/Log"].fields[0];
    assert_eq!(head.uses[0].within, "append");
    assert!(head.uses[0].writes);
}

/// Two programs that link one library: the window, whose view and tools
/// each hold the library's `Text`; the daemon, whose jobs hold its
/// `Diff`, and whose log holds nothing; the library, whose `Text` holds
/// its `Diff`; and a menu of the window's, which holds its tools. Each
/// type is in a file of its own.
fn linked() -> Index {
    // The file of the module `module`, of the type `name` alone, with a
    // field that holds the type `held` names, by its symbol and its name.
    let one = |module: &str, name: &str, held: Option<(&str, &str)>| {
        let text = held.map_or_else(
            || format!("pub struct {name} {{}}"),
            |(_, held)| format!("pub struct {name} {{\n    held: {held},\n}}"),
        );
        let mut file = File::new(&format!("src/{module}.rs"), &text);
        let ty = rust(&format!("{module}/{name}#"));
        file.define(&ty, kind::STRUCT, 0, name, (0, text.lines().count() - 1));
        if let Some((symbol, held)) = held {
            file.define(&format!("{ty}held."), kind::FIELD, 1, "held", (1, 1));
            file.refer(&rust(symbol), 1, held);
        }
        file
    };
    index(&[
        one("lib/text", "Text", Some(("lib/diff/Diff#", "Diff"))),
        one("lib/diff", "Diff", None),
        one("win/view", "Pane", Some(("lib/text/Text#", "Text"))),
        one("win/tools", "Tools", Some(("lib/text/Text#", "Text"))),
        one("daemon/jobs", "Job", Some(("lib/diff/Diff#", "Diff"))),
        one("daemon/log", "Log", None),
        one("win/menu", "Menu", Some(("win/tools/Tools#", "Tools"))),
    ])
}

/// [`linked`], as boxes: the window and the daemon each hold the library
/// `lib`, which owns its code and sits in the level of each. The user
/// comes in at the window's view, which calls the daemon at its log; the
/// admin at the daemon's jobs, which call the window at its tools. When
/// `wired`, each level draws a line to the library from what uses it;
/// else the code alone tells who does. No box owns the menu.
fn linked_boxes(wired: bool) -> Boxes {
    let wired = |lines: &[boxes::Line], to_lib: &[boxes::Line]| {
        let to_lib = if wired { to_lib } else { &[] };
        [lines, to_lib].concat()
    };
    let window = level(
        [0, 0, 800, 500],
        &[("user", left(0)), ("daemon", right(0))],
        &[("view", [60, 80]), ("tools", [380, 80]), ("lib", [60, 300])],
        &wired(
            &[
                line("user", "view"),
                line("view", "daemon"),
                line("daemon", "tools"),
            ],
            &[line("view", "lib"), line("tools", "lib")],
        ),
    );
    let daemon = level(
        [0, 0, 800, 500],
        &[("admin", left(0)), ("window", left(200))],
        &[("jobs", [60, 80]), ("log", [380, 80]), ("lib", [380, 300])],
        &wired(
            &[
                line("admin", "jobs"),
                line("window", "log"),
                line("jobs", "window"),
            ],
            &[line("jobs", "lib")],
        ),
    );
    let app = level(
        [0, 0, 800, 300],
        &[("user", left(0)), ("admin", left(200))],
        &[("window", [60, 80]), ("daemon", [420, 80])],
        &[
            line("user", "window"),
            line("admin", "daemon"),
            line("window", "daemon"),
            line("daemon", "window"),
        ],
    );
    Boxes {
        nodes: by_id(&[
            ("app", part(&[])),
            ("user", outside()),
            ("admin", outside()),
            ("window", part(&[])),
            ("daemon", part(&[])),
            ("view", part(&["src/win/view.rs"])),
            ("tools", part(&["src/win/tools.rs"])),
            ("jobs", part(&["src/daemon/jobs.rs"])),
            ("log", part(&["src/daemon/log.rs"])),
            ("lib", part(&["src/lib"])),
        ]),
        top: boxes::Top {
            drivers: ids(&["user", "admin"]),
            ..top("app", &[], &[line("user", "app"), line("admin", "app")])
        },
        levels: by_id(&[("app", app), ("window", window), ("daemon", daemon)]),
        shared: BTreeMap::new(),
    }
}

/// [`linked_boxes`] with the library split: it opens on the box `text`,
/// which owns the code of `Text`, and the box `more`, which opens on the
/// box `diff`, which owns that of `Diff`. Each of the library and `more`
/// has a level under each holder, which shows the holder's level around
/// it; when `wired`, the library's draws the line of what uses it on to
/// the box it uses.
fn split_boxes(wired: bool) -> Boxes {
    let mut boxes = linked_boxes(wired);
    boxes.nodes.extend(by_id(&[
        ("lib", part(&[])),
        ("text", part(&["src/lib/text.rs"])),
        ("more", part(&[])),
        ("diff", part(&["src/lib/diff.rs"])),
    ]));
    let lib = |from: &str, to: &str| {
        let mut lines = vec![line("text", "more")];
        lines.extend(wired.then(|| line(from, to)));
        level(
            [0, 0, 700, 300],
            &[],
            &[("text", [60, 80]), ("more", [380, 80])],
            &lines,
        )
    };
    let more = level([0, 0, 400, 300], &[], &[("diff", [60, 80])], &[]);
    boxes.shared = by_id(&[
        (
            "lib",
            by_id(&[
                ("window", lib("view", "text")),
                ("daemon", lib("jobs", "more")),
            ]),
        ),
        ("more", by_id(&[("window", more.clone()), ("daemon", more)])),
    ]);
    boxes
}

/// The lines of a level of types, each as its ends.
fn ends(level: &Level) -> Vec<(&str, &str)> {
    let lines = level.lines.iter();
    lines
        .map(|line| (line.from.as_str(), line.to.as_str()))
        .collect()
}

/// The nodes a level places, in id order.
fn parts(level: &Level) -> Vec<&str> {
    level.parts.keys().map(String::as_str).collect()
}

/// The holders `slice` shows the box `opened` under, each with what it
/// shows inside the box there.
fn shown_under<'m>(slice: &'m Slice, opened: &str) -> Vec<(&'m str, Vec<&'m str>)> {
    let under = slice.shared.get(opened).into_iter().flatten();
    under
        .map(|(holder, level)| (holder.as_str(), parts(level)))
        .collect()
}

#[test]
fn a_box_two_boxes_hold_has_its_types_once_and_a_level_of_them_under_each() {
    let map = generated(&linked_boxes(true), &linked());
    // The library's types are found once, its own.
    let (text, diff) = ("app/lib/text/Text", "app/lib/diff/Diff");
    assert_eq!(map.types[text].owner, "lib");
    assert_eq!(map.types[diff].owner, "lib");
    assert_eq!(map.types.len(), 6);
    // It has a level of them under each box that holds it, and none
    // apart from those.
    assert!(!map.levels.contains_key("lib"));
    let holders: Vec<&String> = map.shared["lib"].keys().collect();
    assert_eq!(holders, ["daemon", "window"]);
    let (in_window, in_daemon) = (&map.shared["lib"]["window"], &map.shared["lib"]["daemon"]);
    assert_eq!(parts(in_window), [diff, text]);
    assert_eq!(parts(in_daemon), [diff, text]);
    // Each is wired to the boxes of its holder's level, which use the
    // types there, and to none of the other's: the view and the tools
    // hold the text, in the window; the jobs hold the diff, in the
    // daemon.
    assert_eq!(
        ends(in_window),
        [(text, diff), ("tools", text), ("view", text)]
    );
    assert_eq!(ends(in_daemon), [(text, diff), ("jobs", diff)]);
    // What is held once keeps its one level.
    assert_eq!(parts(&map.levels["view"]), ["app/win/view/Pane"]);
    assert!(!map.shared.contains_key("view"));
    assert_eq!(linked_boxes(true).check(), Ok(()));
}

#[test]
fn the_boxes_inside_a_box_two_boxes_hold_have_a_level_under_each_holder() {
    let boxes = split_boxes(true);
    assert_eq!(boxes.check(), Ok(()));
    let map = generated(&boxes, &linked());
    let (text, diff) = ("app/lib/text/Text", "app/lib/diff/Diff");
    assert_eq!(map.types[text].owner, "text");
    assert_eq!(map.types[diff].owner, "diff");
    // The boxes that own code, one inside the library and one a level
    // further in, each have a level of types under each holder, and
    // none apart from those; the boxes that open on boxes have none.
    let levels: Vec<&String> = map.shared.keys().collect();
    assert_eq!(levels, ["diff", "text"]);
    for owner in ["text", "diff", "lib", "more"] {
        assert!(!map.levels.contains_key(owner), "{owner}");
    }
    for holder in ["window", "daemon"] {
        assert_eq!(parts(&map.shared["text"][holder]), [text], "{holder}");
        assert_eq!(parts(&map.shared["diff"][holder]), [diff], "{holder}");
    }
    // Each is wired to what is around its box under that holder: the
    // library's own boxes, and the holder's, which the library's level
    // there shows around it. The line of the box that no type carries
    // on stays, to its edge.
    assert_eq!(
        ends(&map.shared["text"]["window"]),
        [("tools", text), ("view", text), ("text", "more")]
    );
    assert_eq!(ends(&map.shared["text"]["daemon"]), [("text", "more")]);
    assert_eq!(ends(&map.shared["diff"]["window"]), [("text", diff)]);
    assert_eq!(
        ends(&map.shared["diff"]["daemon"]),
        [("jobs", diff), ("text", diff)]
    );
}

#[test]
fn a_slice_shows_a_box_two_boxes_hold_under_the_holders_its_walk_comes_from() {
    let (text, diff) = ("app/lib/text/Text", "app/lib/diff/Diff");
    // Whether a line is drawn to the library from what uses it, or the
    // code alone leads into it.
    for wired in [true, false] {
        let map = generated(&linked_boxes(wired), &linked());
        // The user comes in at the view, in the window, which holds the
        // library's text: the library is shown in the window. The view
        // calls the daemon at its log, which uses nothing of the
        // library: the daemon is shown, and the library not in it.
        let user = slice(&map, "user");
        assert_eq!(shown_in(user, "app"), ["daemon", "window"], "{wired}");
        assert_eq!(shown_in(user, "window"), ["lib", "view"], "{wired}");
        assert_eq!(shown_in(user, "daemon"), ["log"], "{wired}");
        assert_eq!(
            shown_under(user, "lib"),
            [("window", vec![diff, text])],
            "{wired}"
        );
        assert!(!user.levels.contains_key("lib"), "{wired}");
        assert_eq!((user.boxes, user.types), (5, 4), "{wired}");
        // The admin comes in at the jobs, in the daemon, which hold the
        // library's diff, and call the window at its tools, which hold
        // its text: the library is shown in both, the same types in
        // each, and counted once, as each of its types is.
        let admin = slice(&map, "admin");
        assert_eq!(shown_in(admin, "window"), ["lib", "tools"], "{wired}");
        assert_eq!(shown_in(admin, "daemon"), ["jobs", "lib"], "{wired}");
        assert_eq!(
            shown_under(admin, "lib"),
            [("daemon", vec![diff, text]), ("window", vec![diff, text])],
            "{wired}"
        );
        assert_eq!((admin.boxes, admin.types), (5, 4), "{wired}");
    }
    // Where the view calls no daemon, the user's slice shows none,
    // though the library sits in the daemon too.
    let mut alone = linked_boxes(true);
    let window = alone.levels.get_mut("window").unwrap();
    window.lines.retain(|line| line.to != "daemon");
    let map = generated(&alone, &linked());
    assert_eq!(shown_in(slice(&map, "user"), "app"), ["window"]);
}

#[test]
fn a_line_out_of_a_box_two_boxes_hold_is_followed_under_the_holder_whose_level_draws_it() {
    // The library calls the daemon's jobs back, as the daemon's level
    // draws it: the user, who comes into the library from the window
    // alone, does not start that.
    let mut boxes = linked_boxes(true);
    let daemon = boxes.levels.get_mut("daemon").unwrap();
    daemon.lines.push(line("lib", "jobs"));
    let map = generated(&boxes, &linked());
    let user = slice(&map, "user");
    assert_eq!(shown_in(user, "daemon"), ["log"]);
    assert_eq!(shown_under(user, "lib").len(), 1);
    // The admin's walk follows it, to the jobs it came from.
    let admin = slice(&map, "admin");
    assert_eq!(shown_in(admin, "daemon"), ["jobs", "lib"]);
}

#[test]
fn code_a_holder_owns_in_no_level_leads_into_what_it_holds_under_that_holder() {
    // The window owns the tools' code itself, through a node of its own
    // that no level places, and its view owns the menu, which holds the
    // tools: the user's walk comes to the tools from the view, in the
    // window, and so into the library's text under the window.
    let (text, diff) = ("app/lib/text/Text", "app/lib/diff/Diff");
    let mut boxes = linked_boxes(false);
    boxes.nodes.extend(by_id(&[
        ("view", part(&["src/win/menu.rs"])),
        ("window:code", part(&["src/win/tools.rs"])),
    ]));
    boxes.nodes.remove("tools");
    let window = boxes.levels.get_mut("window").unwrap();
    window.parts.remove("tools");
    window.lines.retain(|line| line.to != "tools");
    // The daemon calls the window no more, and the admin stays in it.
    let daemon = boxes.levels.get_mut("daemon").unwrap();
    daemon.lines.retain(|line| line.to != "window");
    let map = generated(&boxes, &linked());
    assert_eq!(map.types["app/win/tools/Tools"].owner, "window:code");
    let user = slice(&map, "user");
    assert_eq!(shown_in(user, "view"), ["app/win/menu/Menu"]);
    assert_eq!(shown_under(user, "lib"), [("window", vec![diff, text])]);
    assert_eq!(shown_in(user, "daemon"), ["log"]);
}

#[test]
fn a_slice_shows_the_boxes_inside_a_box_two_boxes_hold_under_those_holders_too() {
    let (text, diff) = ("app/lib/text/Text", "app/lib/diff/Diff");
    for wired in [true, false] {
        let map = generated(&split_boxes(wired), &linked());
        let user = slice(&map, "user");
        assert_eq!(
            shown_under(user, "lib"),
            [("window", vec!["more", "text"])],
            "{wired}"
        );
        assert_eq!(shown_under(user, "more"), [("window", vec!["diff"])]);
        assert_eq!(shown_under(user, "text"), [("window", vec![text])]);
        assert_eq!(shown_under(user, "diff"), [("window", vec![diff])]);
        assert_eq!((user.boxes, user.types), (8, 4), "{wired}");
        let admin = slice(&map, "admin");
        for (opened, inside) in [
            ("lib", vec!["more", "text"]),
            ("more", vec!["diff"]),
            ("text", vec![text]),
            ("diff", vec![diff]),
        ] {
            assert_eq!(
                shown_under(admin, opened),
                [("daemon", inside.clone()), ("window", inside)],
                "{opened} {wired}"
            );
        }
        assert_eq!((admin.boxes, admin.types), (8, 4), "{wired}");
    }
}

#[test]
fn a_box_one_box_holds_is_drawn_the_same_told_as_held_or_as_inside_it() {
    // The library split, in the window alone: told as a box the window
    // holds, its levels under that holder.
    let mut held = split_boxes(true);
    held.levels.get_mut("daemon").unwrap().parts.remove("lib");
    held.levels.get_mut("daemon").unwrap().lines.pop();
    for under in held.shared.values_mut() {
        under.remove("daemon");
    }
    // And told as any box inside another, its levels its own.
    let mut once = held.clone();
    for (opened, mut under) in std::mem::take(&mut once.shared) {
        once.levels.insert(opened, under.remove("window").unwrap());
    }
    let (held, once) = (generated(&held, &linked()), generated(&once, &linked()));
    assert_eq!(held.types, once.types);
    for owner in ["text", "diff"] {
        assert_eq!(held.shared[owner]["window"], once.levels[owner], "{owner}");
        assert_eq!(held.shared[owner].len(), 1, "{owner}");
    }
    assert_eq!(once.shared, BTreeMap::new());
    for driver in ["user", "admin"] {
        let (held, once) = (slice(&held, driver), slice(&once, driver));
        for opened in ["lib", "more", "text", "diff"] {
            assert_eq!(
                held.shared[opened]["window"], once.levels[opened],
                "{driver} {opened}"
            );
        }
        assert_eq!(held.levels["window"], once.levels["window"], "{driver}");
        let counts = |slice: &Slice| (slice.boxes, slice.types, slice.outside);
        assert_eq!(counts(held), counts(once), "{driver}");
        assert_eq!((&held.own, &held.ends), (&once.own, &once.ends), "{driver}");
    }
}

#[test]
fn a_box_two_boxes_hold_is_not_inside_itself_unless_its_levels_say_so() {
    let mut boxes = split_boxes(true);
    assert_eq!(boxes.check(), Ok(()));
    // The library inside the box `more`, which is inside it, under one
    // holder.
    let more = boxes.shared.get_mut("more").unwrap();
    let in_window = more.get_mut("window").unwrap();
    in_window.parts.insert("lib".to_owned(), [0, 0]);
    assert_eq!(
        boxes.check().unwrap_err(),
        [
            "shared.lib: `lib` is inside itself",
            "shared.more: `more` is inside itself",
        ]
    );
    // And a holder inside the library it holds.
    let mut boxes = split_boxes(true);
    let lib = boxes.shared.get_mut("lib").unwrap();
    let in_daemon = lib.get_mut("daemon").unwrap();
    in_daemon.parts.insert("lib".to_owned(), [0, 0]);
    in_daemon.parts.insert("window".to_owned(), [0, 0]);
    assert_eq!(
        boxes.check().unwrap_err(),
        [
            "shared.lib.daemon.parts: `lib` is inside itself",
            "shared.lib: `lib` is inside itself",
            "levels.window: `window` is inside itself",
        ]
    );
}

/// A symbol as scip-typescript writes it, of the package `site`.
fn typescript(path: &str) -> String {
    format!("scip-typescript npm site 1.0.0 {path}")
}

/// A symbol as scip-go writes it, of the module `example.com/m`.
fn go(path: &str) -> String {
    format!("scip-go gomod example.com/m v1 {path}")
}

/// An app of three languages: a chat above its turns with tests beside
/// them, a menu of a site, and a linter of two files.
fn laid_out() -> Index {
    let mut lib = File::new("src/lib.rs", "pub fn run() {}\n");
    lib.define(&rust("run()."), kind::FUNCTION, 0, "run", (0, 0));
    let mut chat = File::new(
        "src/chat.rs",
        "use crate::chat::turn::Turn;\n\
         pub struct Chat;\n\
         pub fn open() {\n    \
             let turn = turn::Turn;\n    \
             Turn::start();\n\
         }\n\
         mod tests {\n    \
             fn opens() { Turn::start(); }\n\
         }\n",
    );
    chat.define(&rust("chat/"), kind::MODULE, 0, "use", (0, 8));
    chat.refer(&rust("chat/turn/Turn#"), 0, "Turn");
    chat.define(&rust("chat/Chat#"), kind::STRUCT, 1, "Chat", (1, 1));
    chat.define(&rust("chat/open()."), kind::FUNCTION, 2, "open", (2, 5));
    chat.refer(&rust("chat/turn/"), 3, "turn::");
    chat.refer(&rust("chat/turn/Turn#"), 3, "Turn");
    chat.refer(&rust("chat/turn/Turn#start()."), 4, "start");
    chat.define(&rust("chat/tests/"), kind::MODULE, 6, "tests", (6, 8));
    chat.define(
        &rust("chat/tests/opens()."),
        kind::FUNCTION,
        7,
        "opens",
        (7, 7),
    );
    chat.refer(&rust("chat/turn/Turn#start()."), 7, "start");
    let mut turn = File::new(
        "src/chat/turn.rs",
        "pub struct Turn;\nimpl Turn {\n    pub fn start() {}\n}\n",
    );
    turn.define(&rust("chat/turn/"), kind::MODULE, 0, "pub", (0, 3));
    turn.define(&rust("chat/turn/Turn#"), kind::STRUCT, 0, "Turn", (0, 0));
    turn.define(
        &rust("chat/turn/Turn#start()."),
        kind::METHOD,
        2,
        "start",
        (2, 2),
    );
    let mut mods = File::new("src/chat/parts.rs", "mod inner {}\n");
    mods.define(&rust("chat/parts/"), kind::MODULE, 0, "mod", (0, 0));
    mods.define(&rust("chat/parts/inner/"), kind::MODULE, 0, "inner", (0, 0));
    let mut tests = File::new("src/chat/tests.rs", "fn turns() { Turn::start(); }\n");
    tests.define(
        &rust("chat/tests/turns()."),
        kind::FUNCTION,
        0,
        "turns",
        (0, 0),
    );
    tests.refer(&rust("chat/turn/Turn#start()."), 0, "start");
    let mut suite = File::new("tests/it.rs", "fn it() { run(); }\n");
    suite.define(
        "rust-analyzer cargo app 0.1.0 test/it/it().",
        kind::FUNCTION,
        0,
        "it",
        (0, 0),
    );
    suite.refer(&rust("run()."), 0, "run");
    let mut menu = File::new("site/src/menu.ts", "export class Menu {}\n");
    menu.define(
        &typescript("src/`menu.ts`/"),
        kind::MODULE,
        0,
        "export",
        (0, 0),
    );
    menu.define(
        &typescript("src/`menu.ts`/Menu#"),
        kind::CLASS,
        0,
        "Menu",
        (0, 0),
    );
    let mut one = File::new("lint/a.go", "func Run() {}\n");
    one.define(
        &go("`example.com/m/lint`/Run()."),
        kind::FUNCTION,
        0,
        "Run",
        (0, 0),
    );
    let mut other = File::new("lint/b.go", "func Stop() {}\n");
    other.define(
        &go("`example.com/m/lint`/Stop()."),
        kind::FUNCTION,
        0,
        "Stop",
        (0, 0),
    );
    index(&[lib, chat, turn, mods, tests, suite, menu, one, other])
}

#[test]
fn a_files_module_is_what_it_defines_whatever_its_language_and_its_path() {
    let structure = Structure::of(&laid_out());
    let modules: Vec<(&str, String, &str, bool)> = (structure.files.iter())
        .map(|file| {
            let module = file.module.join("/");
            (file.path.as_str(), module, file.indexer.as_str(), file.test)
        })
        .collect();
    let (rust, ts, go) = ("rust-analyzer", "scip-typescript", "scip-go");
    assert_eq!(
        modules,
        [
            ("lint/a.go", "example/com/m/lint".to_owned(), go, false),
            ("lint/b.go", "example/com/m/lint".to_owned(), go, false),
            ("site/src/menu.ts", "site/src/menu/ts".to_owned(), ts, false),
            // A file above a folder is the module above the folder's.
            ("src/chat.rs", "app/chat".to_owned(), rust, false),
            // One that defines modules alone is the one above them.
            (
                "src/chat/parts.rs",
                "app/chat/parts".to_owned(),
                rust,
                false
            ),
            ("src/chat/tests.rs", String::new(), "", true),
            ("src/chat/turn.rs", "app/chat/turn".to_owned(), rust, false),
            ("src/lib.rs", "app".to_owned(), rust, false),
            ("tests/it.rs", String::new(), "", true),
        ]
    );
    let packages: BTreeSet<&str> = (structure.files.iter())
        .map(|file| file.package.as_str())
        .collect();
    assert_eq!(
        packages,
        BTreeSet::from(["", "app", "example.com/m", "site"])
    );
}

#[test]
fn what_a_file_names_of_anothers_is_told_outside_tests_imports_and_modules() {
    let structure = Structure::of(&laid_out());
    let at = |path: &str| {
        let at = structure.files.iter().position(|file| file.path == path);
        at.unwrap()
    };
    // The import, the module named on the way, the `mod tests` of the
    // file, and the files of tests are none.
    assert_eq!(
        structure.references,
        [Reference {
            from: at("src/chat.rs"),
            to: at("src/chat/turn.rs"),
            count: 2,
            line: 4,
            within: "open".to_owned(),
            name: "Turn".to_owned(),
        }]
    );
}
