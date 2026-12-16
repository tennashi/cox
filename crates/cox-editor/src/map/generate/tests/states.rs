//! Places, effects and states: where the boxes run, what cannot be
//! taken back, and who writes what the boxes share, over small indexes
//! of the shapes rust-analyzer and scip-go write.

use super::*;
use crate::map::generated::{State, Writer};
use crate::map::vocabulary::Effect;

/// The store of [`shop`]: its type, with the functions that change it
/// and the one that reads it, and its two functions of no type.
fn shop_store() -> File {
    let mut store = File::new(
        "src/store.rs",
        "pub struct Store {\n    \
             items: Vec<u32>,\n    \
             db: Connection,\n\
         }\n\
         impl Store {\n    \
             pub fn put(&mut self, item: u32) {\n        \
                 self.items.push(item);\n    \
             }\n    \
             pub fn get(&self) -> usize {\n        \
                 self.items.len()\n    \
             }\n    \
             pub fn save(&self) {\n        \
                 self.db.execute();\n    \
             }\n    \
             pub fn replace(&mut self) {\n        \
                 self.put(1);\n    \
             }\n\
         }\n\
         pub fn wipe(store: &mut Store) {\n    \
             store.items.clear();\n\
         }\n\
         pub fn count(store: &Store) -> usize {\n    \
             store.get()\n\
         }",
    );
    store.define(&rust("store/Store#"), kind::STRUCT, 0, "Store", (0, 3));
    store.define(&rust("store/Store#items."), kind::FIELD, 1, "items", (1, 1));
    store.define(&rust("store/Store#db."), kind::FIELD, 2, "db", (2, 2));
    for (name, lines) in [
        ("put", (5, 7)),
        ("get", (8, 10)),
        ("save", (11, 13)),
        ("replace", (14, 16)),
    ] {
        store.define(
            &rust(&format!("store/impl#[Store]{name}().")),
            kind::METHOD,
            lines.0,
            name,
            lines,
        );
    }
    store.refer(&rust("store/Store#items."), 6, "items");
    store.refer(&rust("store/Store#items."), 9, "items");
    store.refer(&rust("store/Store#db."), 12, "db");
    store.refer(
        "rust-analyzer cargo rusqlite 0.32.0 lib/statement/impl#[`Statement<'_>`]execute().",
        12,
        "execute",
    );
    store.refer(&rust("store/impl#[Store]put()."), 15, "put");
    store.define(&rust("store/wipe()."), kind::FUNCTION, 18, "wipe", (18, 20));
    store.refer(&rust("store/Store#items."), 19, "items");
    store.define(
        &rust("store/count()."),
        kind::FUNCTION,
        21,
        "count",
        (21, 23),
    );
    store.refer(&rust("store/impl#[Store]get()."), 22, "get");
    store
}

/// A shop: a store, which keeps its items and a connection of a
/// library's; a server, which puts items in the store and reads them; an
/// admin, which writes the store's field itself, and saves it; a tool,
/// a function of no type, which wipes the store by the store's own
/// function of no type; and a test, which puts an item too.
fn shop() -> (Index, BTreeMap<String, String>) {
    let store = shop_store();
    let mut server = File::new(
        "src/server.rs",
        "pub struct Server {}\n\
         impl Server {\n    \
             pub fn run(&self, store: &mut Store) {\n        \
                 store.put(1);\n        \
                 store.get();\n    \
             }\n    \
             pub fn peek(&self, store: &Store) {\n        \
                 store.get();\n    \
             }\n\
         }",
    );
    server.define(&rust("server/Server#"), kind::STRUCT, 0, "Server", (0, 0));
    server.define(
        &rust("server/impl#[Server]run()."),
        kind::METHOD,
        2,
        "run",
        (2, 5),
    );
    server.refer(&rust("store/impl#[Store]put()."), 3, "put");
    server.refer(&rust("store/impl#[Store]get()."), 4, "get");
    server.define(
        &rust("server/impl#[Server]peek()."),
        kind::METHOD,
        6,
        "peek",
        (6, 8),
    );
    server.refer(&rust("store/impl#[Store]get()."), 7, "get");

    let mut admin = File::new(
        "src/admin.rs",
        "pub struct Admin {}\n\
         impl Admin {\n    \
             pub fn reset(&self, store: &mut Store) {\n        \
                 store.items = Vec::new();\n        \
                 store.save();\n    \
             }\n\
         }",
    );
    admin.define(&rust("admin/Admin#"), kind::STRUCT, 0, "Admin", (0, 0));
    admin.define(
        &rust("admin/impl#[Admin]reset()."),
        kind::METHOD,
        2,
        "reset",
        (2, 5),
    );
    admin.refer(&rust("store/Store#items."), 3, "items");
    admin.refer(&rust("store/impl#[Store]save()."), 4, "save");

    let mut tools = File::new(
        "src/tools.rs",
        "pub fn sweep(store: &mut Store) {\n    wipe(store);\n    count(store);\n}",
    );
    tools.define(&rust("tools/sweep()."), kind::FUNCTION, 0, "sweep", (0, 3));
    tools.refer(&rust("store/wipe()."), 1, "wipe");
    tools.refer(&rust("store/count()."), 2, "count");

    let mut test = File::new(
        "tests/it.rs",
        "fn it(store: &mut Store) {\n    store.put(1);\n}",
    );
    test.define(&rust("it/it()."), kind::FUNCTION, 0, "it", (0, 2));
    test.refer(&rust("store/impl#[Store]put()."), 1, "put");

    index(&[store, server, admin, tools, test])
}

/// The vocabulary of [`shop`], two drivers starting it, with `more`
/// among its top-level keys.
fn shop_says(more: &str) -> String {
    format!(
        r#"{{
          "nodes": {{
            "shop": {{ "name": "Shop" }},
            "user": {{ "name": "User", "kind": "outside" }},
            "operator": {{ "name": "Operator", "kind": "outside" }},
            "disk": {{ "name": "Disk", "kind": "outside" }},
            "mail": {{ "name": "Mail", "kind": "outside" }},
            "server": {{ "name": "Server", "claims": ["app/server"] }},
            "store": {{ "name": "Store", "claims": ["app/store"] }},
            "admin": {{ "name": "Admin", "claims": ["app/admin"] }},
            "tools": {{ "name": "Tools", "claims": ["app/tools"] }}
          }},
          "top": {{ "center": "shop", "drivers": ["user", "operator"], "right": ["disk", "mail"],
                    "lines": [{{ "from": "user", "to": "shop" }}, {{ "from": "operator", "to": "shop" }}] }},
          "levels": {{
            "shop": {{
              "box": [-400, -260, 800, 520],
              "outer": {{ "user": ["left", -60], "operator": ["left", 60],
                          "disk": ["right", -60], "mail": ["right", 60] }},
              "parts": {{ "server": [-350, -200], "store": [100, -200], "admin": [-350, 100], "tools": [100, 100] }},
              "lines": [
                {{ "from": "user", "to": "server" }},
                {{ "from": "operator", "to": "admin" }},
                {{ "from": {{ "box": "store", "uses": "Statement/execute" }}, "to": "disk", "effect": "commit" }},
                {{ "from": "server", "to": "mail", "effect": "irreversible" }}
              ]
            }}
          }}{more}
        }}"#
    )
}

/// The one state of `map`.
fn state(map: &Generated) -> &State {
    assert_eq!(map.states.len(), 1);
    &map.states[0]
}

/// A state's writers, each as its node, its box, whether it is listed,
/// the drivers that reach it, and what it writes on which line.
type Wrote<'m> = (
    &'m str,
    Option<&'m str>,
    bool,
    Vec<&'m str>,
    Vec<(usize, &'m str)>,
);

fn wrote(state: &State) -> Vec<Wrote<'_>> {
    state
        .writers
        .iter()
        .map(|writer: &Writer| {
            (
                writer.node.as_str(),
                writer.owner.as_deref(),
                writer.listed,
                writer.drivers.iter().map(String::as_str).collect(),
                writer
                    .sites
                    .iter()
                    .map(|site| (site.line, site.writes.as_str()))
                    .collect(),
            )
        })
        .collect()
}

/// The drift of the states of `map`, by id.
fn written(map: &Generated) -> Vec<&str> {
    map.drift
        .iter()
        .filter(|drift| {
            matches!(
                drift.kind,
                DriftKind::UnlistedWrite | DriftKind::UnlistedDriver | DriftKind::StateStale
            )
        })
        .map(|drift| drift.id.as_str())
        .collect()
}

const ORDERS: &str = r#", "states": { "orders": {
    "name": "Orders", "in": "store", "changes": ["Statement/execute"],
    "writers": ["server"], "drivers": ["user"] } }"#;

#[test]
fn a_state_tells_every_place_that_writes_it_and_whether_it_is_listed() {
    let map = generated(&shop_says(ORDERS), &shop());
    let orders = state(&map);
    assert_eq!(
        (
            orders.id.as_str(),
            orders.name.as_str(),
            orders.node.as_str()
        ),
        ("orders", "Orders", "store")
    );
    assert_eq!(orders.types, ["app/store/Store"]);
    // What changes it: a write to its field, a name said to change it,
    // a call of one that does, and its box's function of no type. What
    // only reads, `get` and `count`, does not.
    assert_eq!(
        orders.changing,
        [
            "app/store/Store::put",
            "app/store/Store::replace",
            "app/store/Store::save",
            "store::wipe"
        ]
    );
    // The server only calls `put`; its calls of `get` are no writes. The
    // admin writes the field itself. The tool is a function of no type,
    // so its box stands for it. The test's write is none.
    assert_eq!(
        wrote(orders),
        [
            (
                "app/admin/Admin",
                Some("admin"),
                false,
                vec!["operator"],
                vec![(4, "Store.items"), (5, "Store::save")]
            ),
            (
                "app/server/Server",
                Some("server"),
                true,
                vec!["user"],
                vec![(4, "Store::put")]
            ),
            (
                "tools",
                Some("tools"),
                false,
                vec![],
                vec![(2, "store::wipe")]
            ),
        ]
    );
    let site = &orders.writers[0].sites[0];
    assert_eq!(
        (
            site.file.as_str(),
            site.within.as_str(),
            site.function.as_deref(),
            site.key.as_deref()
        ),
        (
            "src/admin.rs",
            "Admin::reset",
            Some("app/admin/Admin::reset"),
            Some("app/store/Store.items")
        )
    );
    assert_eq!(
        written(&map),
        [
            "unlisted-write:orders|admin",
            "unlisted-write:orders|tools",
            "unlisted-driver:orders|operator"
        ]
    );
    let drift = &map.drift[map
        .drift
        .iter()
        .position(|drift| drift.id == "unlisted-write:orders|admin")
        .unwrap()];
    assert_eq!(drift.nodes, ["admin", "store"]);
    assert_eq!(drift.count, Some(2));
    assert_eq!(
        drift.text,
        "Admin writes Orders in 2 places, but its declaration lists only Server"
    );
    assert_eq!(
        (
            drift.at[0].file.as_str(),
            drift.at[0].line,
            drift.at[0].within.as_str()
        ),
        ("src/admin.rs", 4, "Admin::reset")
    );
    // The page draws from the outline, which has the states whole.
    assert_eq!(
        serde_json::to_value(map.outline()).unwrap()["states"],
        serde_json::to_value(&map.states).unwrap()
    );
}

#[test]
fn a_writer_is_listed_by_its_box_a_box_around_it_or_a_rule_that_picks_it() {
    // A rule lists the types it picks: the admin's code names `save`.
    let listed = |writers: &str| {
        let more = format!(
            r#", "states": {{ "orders": {{ "name": "Orders", "in": "store",
                 "changes": ["Statement/execute"], "writers": {writers} }} }},
               "agreed": [{{ "id": "unlisted-write:orders|tools", "why": "A one-off tool." }}]"#
        );
        generated(&shop_says(&more), &shop())
    };
    let map = listed(r#"["server", { "box": "admin", "uses": "Store/save" }]"#);
    assert_eq!(written(&map), ["unlisted-write:orders|tools"]);
    // Agreed, the drift stays, with why.
    let drift = map
        .drift
        .iter()
        .find(|drift| drift.id == "unlisted-write:orders|tools");
    assert_eq!(drift.unwrap().agreed.as_deref(), Some("A one-off tool."));
    assert!(
        !drift_ids(&map)
            .iter()
            .any(|id| id.starts_with("agreed-stale"))
    );
    // With no drivers listed, any may set a write working.
    assert_eq!(state(&map).drivers, None);
    // The box all the others are inside of lists them all.
    assert_eq!(written(&listed(r#"["shop"]"#)), Vec::<&str>::new());
    // A rule that picks nothing is stale, and lists no one.
    assert_eq!(
        written(&listed(
            r#"["server", "tools", { "box": "admin", "uses": "Store/gone" }]"#
        )),
        [
            "unlisted-write:orders|admin",
            "state-stale:orders|writers|admin (uses Store/gone)"
        ]
    );
}

#[test]
fn a_state_a_rule_picks_is_its_types_alone_and_what_it_names_no_more_is_stale() {
    // Picked by a rule, the state is the store's type; the store's own
    // function of no type is then a writer like any other.
    let more = r#", "states": { "orders": {
        "name": "Orders", "in": { "box": "store", "uses": "Statement/execute" },
        "changes": ["Statement/execute", "Connection/prepare"],
        "writers": ["server", "admin"] } }"#;
    let map = generated(&shop_says(more), &shop());
    let orders = state(&map);
    assert_eq!(orders.rule.as_deref(), Some("uses Statement/execute"));
    assert_eq!(orders.types, ["app/store/Store"]);
    assert_eq!(
        wrote(orders)
            .into_iter()
            .map(|(node, _, listed, _, sites)| (node, listed, sites))
            .collect::<Vec<_>>(),
        [
            (
                "app/admin/Admin",
                true,
                vec![(4, "Store.items"), (5, "Store::save")]
            ),
            ("app/server/Server", true, vec![(4, "Store::put")]),
            ("store", false, vec![(20, "Store.items")]),
        ]
    );
    assert_eq!(
        written(&map),
        [
            "unlisted-write:orders|store",
            "state-stale:orders|changes|Connection/prepare"
        ]
    );
    // A state kept where the code has nothing.
    let more = r#", "states": { "orders": {
        "name": "Orders", "in": { "box": "store", "implements": "Gone" }, "writers": ["shop"] } }"#;
    let map = generated(&shop_says(more), &shop());
    assert_eq!(written(&map), ["state-stale:orders|in"]);
    assert_eq!(state(&map).writers, []);
}

/// A package of Go: a store, whose counter its own methods change and
/// read; an API, which calls both; and a job, a function of no type,
/// which sets the counter itself.
fn go_shop() -> (Index, BTreeMap<String, String>) {
    let go = |path: &str| format!("scip-go gomod example.com/m v1 `example.com/m/pkg`/{path}");
    let mut store = File::new(
        "pkg/store.go",
        "package pkg\ntype Store struct {\n\tn int\n}\n\
         func (s *Store) Inc() {\n\ts.n++\n}\n\
         func (s *Store) N() int {\n\treturn s.n\n}",
    );
    store.define(&go("Store#"), kind::STRUCT, 1, "Store", (1, 3));
    store.define(&go("Store#n."), kind::FIELD, 2, "n", (2, 2));
    store.define(&go("Store#Inc()."), kind::METHOD, 4, "Inc", (4, 6));
    store.refer(&go("Store#n."), 5, "n");
    store.define(&go("Store#N()."), kind::METHOD, 7, "N", (7, 9));
    store.refer(&go("Store#n."), 8, "n");
    let mut api = File::new(
        "pkg/api.go",
        "package pkg\ntype Api struct{}\n\
         func (a *Api) Hit(s *Store) {\n\ts.Inc()\n}\n\
         func (a *Api) Read(s *Store) int {\n\treturn s.N()\n}",
    );
    api.define(&go("Api#"), kind::STRUCT, 1, "Api", (1, 1));
    api.define(&go("Api#Hit()."), kind::METHOD, 2, "Hit", (2, 4));
    api.refer(&go("Store#Inc()."), 3, "Inc");
    api.define(&go("Api#Read()."), kind::METHOD, 5, "Read", (5, 7));
    api.refer(&go("Store#N()."), 6, "N");
    let mut job = File::new(
        "pkg/job.go",
        "package pkg\nfunc Reset(s *Store) {\n\ts.n = 0\n}",
    );
    job.define(&go("Reset()."), kind::FUNCTION, 1, "Reset", (1, 3));
    job.refer(&go("Store#n."), 2, "n");
    index(&[store, api, job])
}

#[test]
fn the_writers_of_a_state_are_found_the_same_way_in_another_language() {
    let vocabulary = r#"{
      "nodes": {
        "m": { "name": "M" },
        "store": { "name": "Store", "files": ["pkg/store.go"] },
        "api": { "name": "API", "files": ["pkg/api.go"] },
        "job": { "name": "Job", "files": ["pkg/job.go"] }
      },
      "top": { "center": "m" },
      "levels": { "m": { "box": [0, 0, 600, 400], "parts": { "store": [0, 0], "api": [300, 0], "job": [0, 200] } } },
      "states": { "count": { "name": "Count", "in": "store", "writers": ["api"] } }
    }"#;
    let map = generated(vocabulary, &go_shop());
    let count = state(&map);
    assert_eq!(count.types, ["example.com/m/pkg/Store"]);
    assert_eq!(count.changing, ["example.com/m/pkg/Store::Inc"]);
    // A map with no drivers tells none for a writer.
    assert_eq!(
        wrote(count),
        [
            (
                "example.com/m/pkg/Api",
                Some("api"),
                true,
                vec![],
                vec![(4, "Store::Inc")]
            ),
            ("job", Some("job"), false, vec![], vec![(3, "Store.n")]),
        ]
    );
    assert_eq!(written(&map), ["unlisted-write:count|job"]);
}

/// A package of TypeScript, as scip-typescript writes it, whose functions
/// are all constants: a log, with the one that changes its head and one
/// that calls it, on one line; and a kernel, which calls the second.
fn ts_shop() -> (Index, BTreeMap<String, String>) {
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
        "shop": { "name": "Shop" },
        "staff": { "name": "Staff", "kind": "outside" },
        "kernel": { "name": "Kernel", "claims": ["shop/src/kernel"] },
        "log": { "name": "Log", "claims": ["shop/src/log"] }
      },
      "top": { "center": "shop", "drivers": ["staff"], "lines": [{ "from": "staff", "to": "shop" }] },
      "levels": { "shop": {
        "box": [0, 0, 600, 400], "outer": { "staff": ["left", 0] },
        "parts": { "kernel": [0, 0], "log": [300, 0] },
        "lines": [{ "from": "staff", "to": "kernel" }]
      } },
      "states": { "entries": { "name": "Entries", "in": "log", "writers": ["kernel"] } }
    }"#;
    let map = generated(vocabulary, &ts_shop());
    let entries = state(&map);
    // The log's constants are its box's functions: the one that writes
    // the field, and the one that calls it.
    assert_eq!(entries.changing, ["ts::append", "ts::bump"]);
    // So the log is no writer of its own state, and the kernel, whose
    // constant calls in, is, reached by the driver that starts it.
    assert_eq!(
        wrote(entries),
        [(
            "kernel",
            Some("kernel"),
            true,
            vec!["staff"],
            vec![(2, "ts::bump")]
        )]
    );
    assert_eq!(written(&map), Vec::<&str>::new());
    // The driver's walk goes on through them, to the type the log keeps.
    assert_eq!(
        shown_in(slice(&map, "staff"), "log"),
        ["shop/src/log/store.ts/Log"]
    );
}

#[test]
fn a_node_is_in_its_place_or_that_of_the_box_around_it() {
    let more = r#", "places": { "cloud": { "name": "Cloud" }, "phone": { "name": "Phone" },
                               "spare": { "name": "Spare" } }"#;
    let says = shop_says(more)
        .replace(
            r#""shop": { "name": "Shop" }"#,
            r#""shop": { "name": "Shop", "place": "cloud" }"#,
        )
        .replace(
            r#""user": { "name": "User", "kind": "outside" }"#,
            r#""user": { "name": "User", "kind": "outside", "place": "phone" }"#,
        )
        .replace(
            r#""tools": { "name": "Tools", "claims": ["app/tools"] }"#,
            r#""tools": { "name": "Tools", "claims": ["app/tools"], "place": "phone" }"#,
        );
    let map = generated(&says, &shop());
    let places: Vec<(&str, &str)> = map
        .places
        .iter()
        .map(|(id, place)| (id.as_str(), place.name.as_str()))
        .collect();
    assert_eq!(
        places,
        [("cloud", "Cloud"), ("phone", "Phone"), ("spare", "Spare")]
    );
    let place = |id: &str| map.nodes[id].place.as_deref();
    assert_eq!(place("shop"), Some("cloud"));
    assert_eq!(
        place("server"),
        Some("cloud"),
        "the shop's, which it is inside of"
    );
    assert_eq!(place("tools"), Some("phone"), "its own");
    assert_eq!(place("user"), Some("phone"));
    assert_eq!(place("disk"), None, "around the shop, not inside it");
    assert_eq!(place("app/server/Server"), None, "a type is in its box's");
    assert_eq!(
        serde_json::to_value(map.outline()).unwrap()["places"]["phone"]["name"],
        "Phone"
    );
}

#[test]
fn a_lines_effect_stays_on_it_as_its_boxes_open() {
    let map = generated(&shop_says(""), &shop());
    let effects = |level: &str| -> Vec<(&str, &str, Option<Effect>)> {
        map.levels[level]
            .lines
            .iter()
            .filter(|line| line.effect.is_some())
            .map(|line| (line.from.as_str(), line.to.as_str(), line.effect))
            .collect()
    };
    assert_eq!(
        effects("shop"),
        [
            ("store", "disk", Some(Effect::Commit)),
            ("server", "mail", Some(Effect::Irreversible))
        ]
    );
    // The rule draws the line on to the type that commits; the line the
    // server keeps at its edge as it opens has its effect too.
    assert_eq!(
        effects("store"),
        [("app/store/Store", "disk", Some(Effect::Commit))]
    );
    assert_eq!(
        effects("server"),
        [("server", "mail", Some(Effect::Irreversible))]
    );
    // And in a driver's slice of the map.
    let user = slice(&map, "user");
    assert!(
        user.levels["shop"]
            .lines
            .iter()
            .any(|line| line.to == "mail" && line.effect == Some(Effect::Irreversible))
    );
    let line = serde_json::to_value(&map.levels["shop"].lines).unwrap();
    assert!(line.to_string().contains(r#""effect":"commit""#), "{line}");
}

/// Whether `value` has one of `keys` anywhere in it.
fn has_key(value: &serde_json::Value, keys: &[&str]) -> bool {
    match value {
        serde_json::Value::Object(map) => map
            .iter()
            .any(|(key, value)| keys.contains(&key.as_str()) || has_key(value, keys)),
        serde_json::Value::Array(items) => items.iter().any(|item| has_key(item, keys)),
        _ => false,
    }
}

#[test]
fn a_vocabulary_with_no_places_effects_or_states_generates_none_of_their_keys() {
    let keys = ["places", "place", "effect", "states"];
    for map in [generated(APP, &app()), generated(DRIVEN, &driven())] {
        assert!(!has_key(&serde_json::to_value(&map).unwrap(), &keys));
        assert!(!has_key(
            &serde_json::to_value(map.outline()).unwrap(),
            &keys
        ));
    }
    // And one that has them does.
    let more = format!(r#"{ORDERS}, "places": {{ "cloud": {{ "name": "Cloud" }} }}"#);
    let says = shop_says(&more).replace(
        r#""shop": { "name": "Shop" }"#,
        r#""shop": { "name": "Shop", "place": "cloud" }"#,
    );
    let map = serde_json::to_value(generated(&says, &shop())).unwrap();
    for key in keys {
        assert!(has_key(&map, &[key]), "{key}");
    }
}
