//! The routes a program registers, each a card of its own.

use super::functions::{cards, lines};
use super::*;
use crate::scip::{Encoding, fixtures};

/// What an index says of a name of a file, wherever the file has it as a
/// word: its symbol, and where it defines it, if it does.
pub(super) struct Name {
    word: &'static str,
    symbol: String,
    defined: Option<Defined>,
}

/// A definition: on a line, and of a function of a module, the lines it
/// spans.
type Defined = (usize, Option<(usize, usize)>);

/// `name`, which the file only names.
fn named(name: &'static str, symbol: &str) -> Name {
    Name {
        word: name,
        symbol: symbol.to_owned(),
        defined: None,
    }
}

/// `name`, which the file defines on `line`, as a variable or a parameter:
/// scip-typescript tells no lines of one, nor of a function inside another.
fn defined(name: &'static str, symbol: &str, line: usize) -> Name {
    Name {
        defined: Some((line, None)),
        ..named(name, symbol)
    }
}

/// `name`, a function of the module, which spans `lines`.
fn function(name: &'static str, symbol: &str, lines: (usize, usize)) -> Name {
    Name {
        defined: Some((lines.0, Some(lines))),
        ..named(name, symbol)
    }
}

/// The symbol `path` of the package, as scip-typescript writes it.
fn own(path: &str) -> String {
    format!("scip-typescript npm shop 1.0.0 src/{path}")
}

/// The symbol of the method `name` of Hono's type `of`, where that
/// resolved.
fn hono(of: &str, name: &str) -> String {
    format!("scip-typescript npm hono 4.11.1 dist/types/`{of}.d.ts`/{name}")
}

/// The file at `path`, indexed by its `names`: one that starts with a `.`
/// is a member's, where it is called, and no other is one after a `.`.
fn indexed(path: &str, text: &str, names: &[Name]) -> File {
    let mut file = File::new(path, text);
    for (line, text) in text.lines().enumerate() {
        for name in names {
            let mut defines = name.defined.filter(|(at, _)| *at == line);
            for (at, _) in text.match_indices(name.word) {
                let start = at + usize::from(name.word.starts_with('.'));
                let end = at + name.word.len();
                let letter = |c: char| c.is_alphanumeric() || "_$./\"".contains(c);
                let member = start > at && !text[end..].starts_with('(');
                if (start == at && text[..at].ends_with(letter))
                    || text[end..].starts_with(|c: char| c.is_alphanumeric())
                    || member
                {
                    continue;
                }
                let number = |number: usize| i32::try_from(number).unwrap();
                let defines = defines.take();
                let spans = defines.and_then(|(_, spans)| spans);
                file.occurrences.push(Occurrence {
                    range: [line, start, end].map(number).to_vec(),
                    symbol: name.symbol.clone(),
                    symbol_roles: defines.map_or(0, |_| role::DEFINITION),
                    enclosing_range: spans.map_or_else(Vec::new, |(from, to)| {
                        let end = file.lines[to].len();
                        [from, 0, to, end].map(number).to_vec()
                    }),
                    ..Occurrence::default()
                });
            }
        }
    }
    file
}

/// The functions the routes call, each of a line of its own.
fn store() -> File {
    let text = "export function list() {}\n\
                export function add() {}\n\
                export function remove() {}\n\
                export function allowed() {}";
    let of = |(line, name)| function(name, &own(&format!("`store.ts`/{name}().")), (line, line));
    let names = ["list", "add", "remove", "allowed"];
    let names: Vec<Name> = names.into_iter().enumerate().map(of).collect();
    indexed("src/store.ts", text, &names)
}

/// The names of the functions of [`store`], as another file names them.
fn stored() -> Vec<Name> {
    let of = |name| named(name, &own(&format!("`store.ts`/{name}().")));
    ["list", "add", "remove", "allowed"].map(of).into()
}

/// `main.ts`, of `text` and `names`, beside what it calls, each in a box
/// of its own.
pub(super) fn mapped(text: &str, names: Vec<Name>) -> Generated {
    mapped_with(text, names, |_| {})
}

/// The same, the index first changed as `with` does.
fn mapped_with(text: &str, names: Vec<Name>, with: impl FnOnce(&mut Index)) -> Generated {
    let names: Vec<Name> = names.into_iter().chain(stored()).collect();
    let mut index = index(&[indexed("src/main.ts", text, &names), store()]);
    with(&mut index);
    generated(&main_and_store(), &index)
}

fn main_and_store() -> Boxes {
    let parts: [(&str, &[&str], [i32; 2]); 2] = [
        ("main", &["src/main.ts", "src/paths.ts"], [0, 0]),
        ("store", &["src/store.ts"], [300, 0]),
    ];
    one_level("shop", [0, 0, 600, 400], &parts)
}

/// The names of the routes of `map`, in the order they are written in.
fn routes(map: &Generated) -> Vec<&str> {
    let mut routes: Vec<_> = (map.functions.iter())
        .filter(|(id, _)| map.nodes[*id].code.as_deref() == Some("route"))
        .map(|(_, free)| (&free.function.file, free.function.line, free))
        .collect();
    routes.sort_by_key(|(file, line, free)| (*file, *line, &free.function.name));
    let names = routes.into_iter();
    names
        .map(|(_, _, free)| free.function.name.as_str())
        .collect()
}

/// What the function `name` of `main.ts` calls, by name, each with how
/// often.
fn calls<'m>(map: &'m Generated, name: &str) -> Vec<(&'m str, usize)> {
    let function = &map.functions[&format!("shop/src/main.ts::{name}")].function;
    let calls = function.calls.iter();
    calls
        .map(|call| {
            let name = call.name.strip_prefix("ts::").unwrap_or(&call.name);
            (name, call.count)
        })
        .collect()
}

/// Which functions name the function `name` of `store.ts`, in the order of
/// the places.
fn users<'m>(map: &'m Generated, name: &str) -> Vec<&'m str> {
    let function = &map.functions[&format!("shop/src/store.ts::{name}")].function;
    let uses = function.uses.iter();
    uses.map(|used| used.within.as_str()).collect()
}

pub(super) const SETUP: &str = "\
import type { Hono } from \"hono\";
import { list, add } from \"./store\";
export function setup(app: Hono, deps: Deps) {
  app.get(\"/brands\", async (c) => {
    c.json(list());
  });
  app.post(\"/brands\", async (c) => c.json(add(list())));
  allowed();
}";

/// The names of [`SETUP`] whatever resolved, but Hono's own.
pub(super) fn setup() -> Vec<Name> {
    setup_to(8)
}

/// The same of a `setup` that ends on line `end`.
pub(super) fn setup_to(end: usize) -> Vec<Name> {
    vec![
        function("setup", &own("`main.ts`/setup()."), (2, end)),
        defined("app", &own("`main.ts`/setup().(app)"), 2),
    ]
}

/// The name of Hono where it did not resolve: what the file alone calls by
/// it.
pub(super) fn unresolved() -> Name {
    named("Hono", "local 1")
}

#[test]
fn a_route_is_a_card_beside_the_function_that_registers_it() {
    let without = mapped(SETUP, setup().into_iter().chain([unresolved()]).collect());
    let resolved = [
        named("Hono", &hono("hono", "Hono#")),
        named(".get", &hono("hono-base", "Hono#get.")),
        named(".post", &hono("hono-base", "Hono#post.")),
        named(".json", &hono("context", "Context#json.")),
    ];
    let with = mapped(SETUP, setup().into_iter().chain(resolved).collect());
    for map in [&without, &with] {
        let (get, post) = (
            "shop/src/main.ts::GET /brands",
            "shop/src/main.ts::POST /brands",
        );
        let setup = "shop/src/main.ts::setup";
        assert_eq!(cards(map, "main"), [get, post, setup]);
        assert_eq!(calls(map, "GET /brands"), [("list", 1)]);
        assert_eq!(calls(map, "POST /brands"), [("add", 1), ("list", 1)]);
        assert_eq!(
            calls(map, "setup"),
            [("GET /brands", 1), ("POST /brands", 1), ("allowed", 1)]
        );
        assert_eq!(users(map, "list"), ["GET /brands", "POST /brands"]);
        // The function names its routes, and of the store what its own
        // code does; the store's line is from the one that names it most.
        assert_eq!(
            lines(map, "main"),
            [
                (post, "store", false),
                (setup, get, false),
                (setup, post, false)
            ]
        );
        let used = &map.functions[get].function.uses;
        assert_eq!(used.len(), 1);
        assert_eq!((used[0].within.as_str(), used[0].line), ("setup", 4));
        assert_eq!(used[0].node.as_deref(), Some(setup));
    }
    assert_eq!(without.functions, with.functions);
}

#[test]
fn a_route_is_a_function_to_the_map_that_says_it_is_a_route() {
    let map = mapped(SETUP, setup().into_iter().chain([unresolved()]).collect());
    let id = "shop/src/main.ts::GET /brands";
    let node = &map.nodes[id];
    assert_eq!(node.kind, NodeKind::Function);
    assert_eq!(node.name, "GET /brands");
    assert_eq!(node.code.as_deref(), Some("route"));
    let outline = serde_json::to_value(map.outline()).unwrap();
    let kind = |id: &str| outline["functions"][id]["kind"].clone();
    assert_eq!(kind(id), "route");
    assert_eq!(kind("shop/src/main.ts::setup"), "function");
    let detail = serde_json::to_value(map.detail(id)).unwrap();
    assert_eq!(detail["function"]["key"], id);
    assert_eq!(detail["function"]["line"], 4);
}

#[test]
fn a_call_of_that_name_on_anything_else_is_no_route() {
    let text = "\
import { Hono } from \"hono\";
import { list } from \"./store\";
const cache = new Map();
const client = make();
function setup(app, given: Other, c: Context) {
  cache.get(\"/a\", list);
  client.get(\"/b\", list);
  app.get(\"/c\", list);
  given.get(\"/d\", list);
  c.get(\"/e\", list);
  headers.get(\"/f\", list);
  new Other().get(\"/g\", list);
  gone.get(\"/h\", list);
}
const app = new Hono();
app.get(\"/alone\");
app.use(\"/i\", list);
app.route(\"/j\", list);";
    let names = || {
        vec![
            unresolved(),
            named("Other", "local 2"),
            defined("cache", &own("`main.ts`/cache."), 2),
            defined("client", &own("`main.ts`/client."), 3),
            function("setup", &own("`main.ts`/setup()."), (4, 13)),
            defined("given", &own("`main.ts`/setup().(given)"), 4),
            defined("c", &own("`main.ts`/setup().(c)"), 4),
        ]
    };
    let map = mapped(text, names());
    assert_eq!(routes(&map), [""; 0]);
    assert_eq!(calls(&map, "setup"), [("list", 8)]);
    // Where the index knows the method, it says whose it is.
    let of_map = [named(
        ".get",
        "scip-typescript npm typescript 5.9.3 lib/Map#get().",
    )];
    let map = mapped(
        "import { Hono } from \"hono\";\nconst app = new Hono();\napp.get(\"/a\", list);",
        [unresolved(), defined("app", &own("`main.ts`/app."), 1)]
            .into_iter()
            .chain(of_map)
            .collect(),
    );
    assert_eq!(routes(&map), [""; 0]);
}

#[test]
fn a_name_is_followed_by_its_symbol_and_not_by_its_text() {
    // Inside, `app` is another, of a type that is not told.
    let text = "\
import { Hono as Server } from \"hono\";
const app = new Server();
app.get(\"/outer\", list);
function inner(app) {
  app.get(\"/inner\", list);
}";
    let mut names = vec![
        named("Server", "local 1"),
        function("inner", &own("`main.ts`/inner()."), (3, 5)),
    ];
    names.push(defined("app", &own("`main.ts`/app."), 1));
    let map = mapped_with(text, names, |index| {
        for occurrence in &mut index.documents[0].occurrences {
            if occurrence.symbol.ends_with("/app.") && occurrence.range[0] >= 3 {
                occurrence.symbol = own("`main.ts`/inner().(app)");
                occurrence.symbol_roles = i32::from(occurrence.range[0] == 3);
            }
        }
    });
    assert_eq!(routes(&map), ["GET /outer"]);
}

/// A file that registers `routes` on its own `app`, on the lines from 3.
fn on_its_own(routes: &str) -> String {
    format!(
        "import {{ Hono }} from \"hono\";\nimport {{ list }} from \"./store\";\n\
         export const app = new Hono();\n{routes}"
    )
}

fn app_names() -> Vec<Name> {
    vec![unresolved(), defined("app", &own("`main.ts`/app."), 2)]
}

#[test]
fn all_a_route_is_given_is_its_code() {
    let text = on_its_own(
        "app.get(\"/named\", list);\n\
         app.post(\"/after\", allowed, async (c) => c.json(add()));\n\
         app.put(\"/wrapped\", handle(\"put\", async (c, call) => {\n  remove();\n}));",
    );
    let map = mapped(&text, app_names());
    assert_eq!(routes(&map), ["GET /named", "POST /after", "PUT /wrapped"]);
    assert_eq!(calls(&map, "GET /named"), [("list", 1)]);
    assert_eq!(calls(&map, "POST /after"), [("add", 1), ("allowed", 1)]);
    assert_eq!(calls(&map, "PUT /wrapped"), [("remove", 1)]);
    let sig = |name: &str| {
        let function = &map.functions[&format!("shop/src/main.ts::{name}")].function;
        function.sig.as_str()
    };
    assert_eq!(sig("GET /named"), "app.get(\"/named\", list)");
    assert_eq!(
        sig("POST /after"),
        "app.post(\"/after\", allowed, async (c) =>"
    );
    assert_eq!(
        sig("PUT /wrapped"),
        "app.put(\"/wrapped\", handle(\"put\", async (c, call) =>"
    );
}

#[test]
fn a_route_is_documented_by_the_comment_right_above_it() {
    let text = on_its_own(
        "/**\n * Lists all. And more.\n * @returns them\n */\napp.get(\"/a\", list);\n\
         // Not this one.\napp.get(\"/b\", list);\n\
         /** Nor this. */\n\napp.get(\"/c\", list);",
    );
    let map = mapped(&text, app_names());
    let doc = |name: &str| {
        let function = &map.functions[&format!("shop/src/main.ts::{name}")].function;
        function.doc.as_str()
    };
    assert_eq!(doc("GET /a"), "Lists all.");
    assert_eq!((doc("GET /b"), doc("GET /c")), ("", ""));
}

#[test]
fn routes_chained_on_one_line_each_have_their_own_code() {
    let text = on_its_own("app.get(\"/a\", (c) => list()).post(\"/b\", (c) => add());");
    let map = mapped(&text, app_names());
    assert_eq!(routes(&map), ["GET /a", "POST /b"]);
    assert_eq!(calls(&map, "GET /a"), [("list", 1)]);
    assert_eq!(calls(&map, "POST /b"), [("add", 1)]);
    let post = &map.functions["shop/src/main.ts::POST /b"].function;
    assert_eq!(post.sig, ".post(\"/b\", (c) =>");
}

#[test]
fn a_file_that_registers_a_route_as_it_is_loaded_uses_it() {
    let map = mapped(&on_its_own("app.get(\"/a\", list);"), app_names());
    let used = &map.functions["shop/src/main.ts::GET /a"].function.uses;
    let used: Vec<_> = used
        .iter()
        .map(|used| (used.within.as_str(), used.line, used.node.as_deref()))
        .collect();
    assert_eq!(used, [("main.ts", 4, Some("main"))]);
}

#[test]
fn a_path_is_told_with_what_is_put_before_it_and_the_constants_it_names() {
    let text = "\
import { Hono } from \"hono\";
import { list } from \"./store\";
import { ITEMS } from \"./paths\";
const S = `/stores/:id`;
const app = new Hono().basePath(\"/v1\").use(allowed);
app.get(\"/\", list);
app.get(ITEMS, list);
app.get(`${S}/items`, list);
app.get(S + '/' + \"items\\\\d\", list);
app.basePath(\"/sub/\").get(\"/x\", list);
app.all(`${given.prefix}*`, list);
app.get(pathOf(\"/table\"), list);
app.get(later, list);
let later = \"/later\";";
    let names = vec![
        unresolved(),
        named("ITEMS", &own("`paths.ts`/ITEMS.")),
        defined("S", &own("`main.ts`/S."), 3),
        defined("app", &own("`main.ts`/app."), 4),
        defined("later", &own("`main.ts`/later."), 13),
    ];
    let paths = indexed(
        "src/paths.ts",
        "export const ITEMS = \"/items\" as const;",
        &[defined("ITEMS", &own("`paths.ts`/ITEMS."), 0)],
    );
    let map = mapped_with(text, names, |of| {
        of.documents.extend(index(&[paths]).documents);
    });
    assert_eq!(
        routes(&map),
        [
            "GET /v1",
            "GET /v1/items",
            "GET /v1/stores/:id/items",
            "GET /v1/stores/:id/items\\d",
            "GET /v1/sub/x",
            "ALL /v1/${given.prefix}*",
        ]
    );
}

#[test]
fn one_call_for_several_methods_or_paths_is_one_route() {
    let text = on_its_own(
        "app.on([\"PUT\", \"delete\"], \"/lock\", allowed, () => remove());\n\
         app.on(\"PURGE\", [\"/a\", \"/b\"], () => list());",
    );
    let map = mapped(&text, app_names());
    assert_eq!(routes(&map), ["PUT|DELETE /lock", "PURGE /a|/b"]);
    assert_eq!(
        calls(&map, "PUT|DELETE /lock"),
        [("allowed", 1), ("remove", 1)]
    );
}

#[test]
fn a_call_that_registers_a_table_leaves_its_code_where_it_is() {
    let text = "\
import { Hono } from \"hono\";
import { list, add } from \"./store\";
export function setup(app: Hono, table) {
  for (const route of table) {
    app.on(route.method, \"/a\", () => list());
    app.on(\"GET\", route.path, () => add());
    app.on([\"GET\", route.method], \"/b\", () => list());
  }
}";
    let names = vec![
        unresolved(),
        function("setup", &own("`main.ts`/setup()."), (2, 8)),
        defined("app", &own("`main.ts`/setup().(app)"), 2),
    ];
    let map = mapped(text, names);
    assert_eq!(cards(&map, "main"), ["shop/src/main.ts::setup"]);
    assert_eq!(calls(&map, "setup"), [("list", 2), ("add", 1)]);
}

#[test]
fn routes_of_one_name_in_a_file_are_told_apart() {
    let text =
        on_its_own("app.get(\"/a\", list);\napp.get(\"/a\", add);\napp.get(\"/a\", remove);");
    let map = mapped(&text, app_names());
    let ids = ["GET /a", "GET /a(+1)", "GET /a(+2)"];
    let of = ids.map(|id| format!("shop/src/main.ts::{id}"));
    assert_eq!(cards(&map, "main"), of);
    assert_eq!(routes(&map), ["GET /a"; 3]);
    let called = ids.map(|id| calls(&map, id));
    assert_eq!(called, [[("list", 1)], [("add", 1)], [("remove", 1)]]);
    // In the order they are written in, not the one a chain is made in.
    let text = on_its_own("app.get(\"/a\", list).get(\"/a\", add);");
    let map = mapped(&text, app_names());
    assert_eq!(calls(&map, "GET /a"), [("list", 1)]);
    assert_eq!(calls(&map, "GET /a(+1)"), [("add", 1)]);
}

const SHARED: &str = "\
import { Hono } from \"hono\";
import { list, add, remove, allowed } from \"./store\";
export function setup(app: Hono) {
  const found = () => list();
  const made = (async () => { found(); add(); }) as Make;
  function gone() { remove(); }
  const both = () => allowed();
  const wrapped = memo(() => remove());
  app.get(\"/a\", () => found());
  app.post(\"/a\", () => made());
  app.put(\"/a\", both);
  app.delete(\"/a\", wrapped);
  both();
}";

fn shared_names() -> Vec<Name> {
    vec![
        unresolved(),
        function("setup", &own("`main.ts`/setup()."), (2, 13)),
        defined("app", &own("`main.ts`/setup().(app)"), 2),
        defined("found", "local 2", 3),
        defined("made", "local 3", 4),
        defined("gone", "local 4", 5),
        defined("both", "local 5", 6),
        defined("wrapped", "local 6", 7),
    ]
}

#[test]
fn a_function_inside_another_is_the_code_of_each_route_that_reaches_it() {
    let map = mapped(SHARED, shared_names());
    assert_eq!(calls(&map, "GET /a"), [("list", 1)]);
    // One reached through another too.
    assert_eq!(calls(&map, "POST /a"), [("list", 1), ("add", 1)]);
    assert_eq!(calls(&map, "PUT /a"), [("allowed", 1)]);
    // What a call makes of a function is no function declared there.
    assert_eq!(calls(&map, "DELETE /a"), []);
    // The function around has its own code, what it reaches itself and
    // what no route does.
    assert_eq!(
        calls(&map, "setup"),
        [
            ("remove", 2),
            ("allowed", 1),
            ("GET /a", 1),
            ("POST /a", 1),
            ("PUT /a", 1),
            ("DELETE /a", 1)
        ]
    );
    assert_eq!(users(&map, "list"), ["GET /a", "POST /a"]);
    assert_eq!(users(&map, "allowed"), ["PUT /a", "setup"]);
}

#[test]
fn what_no_route_reaches_shares_what_it_calls_with_the_routes() {
    let text = "\
import { Hono } from \"hono\";
import { list } from \"./store\";
export function setup(app: Hono) {
  const found = () => list();
  const gone = () => found();
  app.get(\"/a\", () => found());
}";
    let names = vec![
        unresolved(),
        function("setup", &own("`main.ts`/setup()."), (2, 6)),
        defined("app", &own("`main.ts`/setup().(app)"), 2),
        defined("found", "local 2", 3),
        defined("gone", "local 3", 4),
    ];
    let map = mapped(text, names);
    assert_eq!(calls(&map, "GET /a"), [("list", 1)]);
    assert_eq!(calls(&map, "setup"), [("list", 1), ("GET /a", 1)]);
}

#[test]
fn a_function_without_its_lines_runs_on_past_the_routes_it_registers() {
    let names = vec![
        unresolved(),
        defined("setup", &own("`main.ts`/setup()."), 2),
        defined("app", &own("`main.ts`/setup().(app)"), 2),
    ];
    let map = mapped(SETUP, names);
    assert_eq!(
        calls(&map, "setup"),
        [("GET /brands", 1), ("POST /brands", 1), ("allowed", 1)]
    );
}

#[test]
fn a_reference_routes_share_is_one_of_the_code() {
    let names: Vec<Name> = shared_names().into_iter().chain(stored()).collect();
    let index = index(&[indexed("src/main.ts", SHARED, &names), store()]);
    let structure = Structure::of(&index);
    let [reference] = &structure.references[..] else {
        panic!("one file names another: {:?}", structure.references);
    };
    // Those of the line of the imports are none.
    assert_eq!(reference.count, 5);
    assert_eq!((reference.line, reference.within.as_str()), (4, "GET /a"));
}

#[test]
fn a_slice_reaches_a_route_through_what_registers_it() {
    let names: Vec<Name> = (setup().into_iter())
        .chain([unresolved()])
        .chain(stored())
        .collect();
    let index = index(&[
        indexed("src/main.ts", SETUP, &names),
        indexed(
            "src/start.ts",
            "import { setup } from \"./main\";\nconst started = 1;\nsetup();",
            &[
                named("setup", &own("`main.ts`/setup().")),
                defined("started", &own("`start.ts`/started."), 1),
            ],
        ),
        store(),
    ]);
    let mut boxes = one_level(
        "shop",
        [0, 0, 900, 400],
        &[
            ("start", &["src/start.ts"], [0, 0]),
            ("main", &["src/main.ts"], [300, 0]),
            ("store", &["src/store.ts"], [600, 0]),
        ],
    );
    driven_by(&mut boxes, "guest", 0, "start");
    let map = generated(&boxes, &index);
    let guest = slice(&map, "guest");
    assert_eq!(
        shown_in(guest, "main"),
        [
            "shop/src/main.ts::GET /brands",
            "shop/src/main.ts::POST /brands",
            "shop/src/main.ts::setup",
        ]
    );
    // And what the routes call, but not what nothing calls.
    assert_eq!(
        shown_in(guest, "store"),
        ["add", "allowed", "list"].map(|name| format!("shop/src/store.ts::{name}"))
    );
}

#[test]
fn a_place_is_counted_as_the_index_counts_after_other_letters() {
    // Each of these letters is one of UTF-16 and three bytes of the text.
    let text = on_its_own(
        "/* \u{3042}\u{3044}\u{3046} */ app.get(\"/\u{5e97}\", () => list()).get(\"/b\", () => add());",
    );
    let map = mapped_with(&text, app_names(), |index| {
        for document in &mut index.documents {
            document.position_encoding = 2;
            let lines: Vec<&str> = document.text.split('\n').collect();
            for occurrence in &mut document.occurrences {
                let line = lines[usize::try_from(occurrence.range[0]).unwrap()];
                for at in &mut occurrence.range[1..3] {
                    let byte = usize::try_from(*at).unwrap();
                    *at = i32::try_from(Encoding::Utf16.character(line, byte)).unwrap();
                }
            }
        }
    });
    assert_eq!(routes(&map), ["GET /b", "GET /\u{5e97}"]);
    assert_eq!(calls(&map, "GET /\u{5e97}"), [("list", 1)]);
    assert_eq!(calls(&map, "GET /b"), [("add", 1)]);
}

#[test]
fn a_file_of_tests_or_one_cut_short_registers_none() {
    let text = on_its_own("app.get(\"/a\", list);");
    let map = mapped_with(&text, app_names(), |index| {
        index.documents[0].relative_path = "src/main.test.ts".to_owned();
    });
    assert_eq!(routes(&map), [""; 0]);
    // Whatever a file ends in, it reads.
    for end in [
        "app.get(\"/\u{3042}",
        "app.get(`${",
        "app.get(\"/a\", ",
        "app.get(",
    ] {
        mapped(&on_its_own(end), app_names());
    }
}

#[test]
fn what_a_name_is_made_of_itself_is_followed_no_further() {
    let text = on_its_own(
        "const loop = loop.basePath(\"/y\");\n\
         const P = P + \"/x\";\n\
         loop.get(\"/a\", list);\n\
         app.get(P, list);",
    );
    let mut names = app_names();
    names.push(defined("loop", &own("`main.ts`/loop."), 3));
    names.push(defined("P", &own("`main.ts`/P."), 4));
    let map = mapped(&text, names);
    let [path] = &routes(&map)[..] else {
        panic!("one is a route: {:?}", routes(&map));
    };
    assert!(path.starts_with("GET ${") && path.ends_with("/x"), "{path}");
}

#[test]
fn the_routes_of_a_real_program_are_the_same_whether_hono_resolved() {
    let map = |index: &[u8]| {
        let mut index = Index::decode(index).unwrap();
        for document in &mut index.documents {
            let mut files = fixtures::HONO_FILES.iter();
            let (_, text) = files
                .find(|(path, _)| *path == document.relative_path)
                .unwrap();
            (*text).clone_into(&mut document.text);
        }
        generated(&main_and_store(), &index)
    };
    let (with, without) = (map(fixtures::HONO_INDEX), map(fixtures::NO_HONO_INDEX));
    for map in [&with, &without] {
        assert_eq!(
            routes(map),
            [
                "GET /api",
                "POST /api/items",
                "DELETE /api/items/:id",
                "GET /api/items/:id",
                "GET /a",
                "GET /b",
                "PUT|DELETE /lock",
                "ALL /v2/any/*",
            ]
        );
        assert_eq!(calls(map, "POST /api/items"), [("add", 1), ("guard", 1)]);
        assert_eq!(calls(map, "GET /api/items/:id"), [("named", 1)]);
        assert_eq!(calls(map, "DELETE /api/items/:id"), [("remove", 1)]);
        assert_eq!(calls(map, "GET /a"), [("list", 1)]);
        assert_eq!(calls(map, "GET /b"), [("list", 1), ("add", 1)]);
        assert_eq!(
            calls(map, "routes"),
            [
                ("GET /a", 1),
                ("GET /b", 1),
                ("PUT|DELETE /lock", 1),
                ("ALL /v2/any/*", 1)
            ]
        );
    }
    let routes_of = |map: &Generated| -> Vec<_> {
        let functions = map.functions.iter();
        let routes = functions.filter(|(id, _)| map.nodes[*id].code.as_deref() == Some("route"));
        routes.map(|(_, free)| free.function.clone()).collect()
    };
    assert_eq!(routes_of(&with), routes_of(&without));
}

#[test]
fn a_router_is_told_by_what_a_function_answers_or_a_type_stands_for() {
    let text = "\
import { Hono } from \"hono\";
import { list } from \"./store\";
type App = Hono<Env>;
function wrap(app: App): Hono { return app; }
const made = (): Hono | null => null;
function plain(app: Hono): Other { return app; }
export function setup(app: App, given: Hono | null, one: Other | string) {
  app.get(\"/alias\", list);
  given!.get(\"/union\", list);
  (wrap(app) satisfies Hono).get(\"/answered\", list);
  made().get(\"/made\", list);
  plain(app).get(\"/other\", list);
  one.get(\"/one\", list);
  gone().get(\"/gone\", list);
}
class Server {
  router = new Hono();
  start() { this.router.get(\"/field\", list); }
}";
    let names = vec![
        unresolved(),
        defined("App", &own("`main.ts`/App#"), 2),
        defined("wrap", &own("`main.ts`/wrap()."), 3),
        defined("made", &own("`main.ts`/made."), 4),
        defined("plain", &own("`main.ts`/plain()."), 5),
        function("setup", &own("`main.ts`/setup()."), (6, 14)),
        defined("app", &own("`main.ts`/setup().(app)"), 6),
        defined("given", &own("`main.ts`/setup().(given)"), 6),
        defined("one", &own("`main.ts`/setup().(one)"), 6),
        defined("router", &own("`main.ts`/Server#router."), 16),
    ];
    let map = mapped_with(text, names, |index| {
        // `indexed` has no member that is not called.
        let line = text.lines().nth(17).unwrap();
        let at = line.find("router").unwrap();
        index.documents[0].occurrences.push(Occurrence {
            range: [17, at, at + 6]
                .map(|number| i32::try_from(number).unwrap())
                .into(),
            symbol: own("`main.ts`/Server#router."),
            ..Occurrence::default()
        });
    });
    assert_eq!(
        routes(&map),
        [
            "GET /alias",
            "GET /union",
            "GET /answered",
            "GET /made",
            "GET /field"
        ]
    );
}

#[test]
fn a_path_is_told_by_the_member_of_a_constant_object_or_an_enum() {
    let text = on_its_own(
        "const PATHS = { a: \"/a\", \"b\": { c: \"/c\" }, at: pathOf() } as const;\n\
         enum P { D = \"/d\", E }\n\
         let changed = { f: \"/f\" };\n\
         app.get(PATHS.a, list);\n\
         app.get(`${PATHS.b.c}/x`, list);\n\
         app.get(P.D, list);\n\
         app.get(P.E, list);\n\
         app.get(PATHS.at, list);\n\
         app.get(changed.f, list);",
    );
    let mut names = app_names();
    names.extend([
        defined("PATHS", &own("`main.ts`/PATHS."), 3),
        defined("P", &own("`main.ts`/P#"), 4),
        defined("changed", &own("`main.ts`/changed."), 5),
    ]);
    let map = mapped(&text, names);
    assert_eq!(routes(&map), ["GET /a", "GET /c/x", "GET /d"]);
}

#[test]
fn a_path_starts_at_the_root_whether_it_says_so() {
    let text =
        on_its_own("app.get(\"\", list);\napp.post(\"items\", list);\napp.all(\"*\", list);");
    let map = mapped(&text, app_names());
    assert_eq!(routes(&map), ["GET /", "POST /items", "ALL /*"]);
}

#[test]
fn a_comment_in_a_chain_is_not_of_the_signature() {
    let text = on_its_own(
        "new Hono() // Lists them.\n  .get(\"/a\", (c) => list())\n  /** Adds one. */\n  .post(\"/b\", (c) => add());",
    );
    let map = mapped(&text, app_names());
    let sig = |name: &str| {
        let function = &map.functions[&format!("shop/src/main.ts::{name}")].function;
        function.sig.clone()
    };
    assert_eq!(sig("GET /a"), "new Hono().get(\"/a\", (c) =>");
    assert_eq!(sig("POST /b"), ".post(\"/b\", (c) =>");
}

#[test]
fn a_file_that_starts_with_the_mark_of_its_encoding_reads_as_one_without() {
    let text = on_its_own("app.get(\"/a\", () => list());");
    let map = mapped_with(&text, app_names(), |index| {
        index.documents[0].text.insert(0, '\u{feff}');
    });
    assert_eq!(routes(&map), ["GET /a"]);
    assert_eq!(calls(&map, "GET /a"), [("list", 1)]);
}

#[test]
fn a_function_declared_in_the_code_of_a_route_is_of_that_route_alone() {
    let text = "\
import { Hono } from \"hono\";
import { list, add } from \"./store\";
export function setup(app: Hono) {
  function found() { return list(); }
  async function saved() { found(); add(); }
  app.get(\"/a\", () => {
    const unused = () => found();
    saved();
  });
}";
    let names = vec![
        unresolved(),
        function("setup", &own("`main.ts`/setup()."), (2, 9)),
        defined("app", &own("`main.ts`/setup().(app)"), 2),
        defined("found", "local 2", 3),
        defined("saved", "local 3", 4),
        defined("unused", "local 4", 6),
    ];
    let map = mapped(text, names);
    assert_eq!(calls(&map, "GET /a"), [("list", 1), ("add", 1)]);
    assert_eq!(calls(&map, "setup"), [("GET /a", 1)]);
}

#[test]
fn a_file_with_elements_registers_its_routes() {
    let text = on_its_own("app.get(\"/a\", (c) => c.html(<Page items={list()} />));");
    let of = |index: &Index| Structure::of(index).references[0].within.clone();
    let names: Vec<Name> = app_names().into_iter().chain(stored()).collect();
    assert_eq!(
        of(&index(&[indexed("src/main.tsx", &text, &names), store()])),
        "GET /a"
    );
}
