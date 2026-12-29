//! The parts a draft makes of a box: one for each module of its source,
//! to any depth, with the lines between them, and what the meaning says
//! of them.

use std::collections::BTreeMap;

use serde_json::json;

use super::{Repo, kit_is_a_box, kitted, lines, owns};
use crate::map::ael::draft::plan::{Part, Plan};
use crate::map::ael::draft::told;

/// A Rust text that declares `count` types, after `uses`.
fn types(uses: &str, count: usize) -> String {
    let types = (0..count).map(|nth| format!("pub struct T{nth};\n"));
    uses.chars()
        .chain(types.flat_map(|ty| ty.chars().collect::<Vec<_>>()))
        .collect()
}

/// The crate `name` with the files `files` of its source, each by its
/// path under `src`, beside its `main.rs`.
fn crate_of(name: &'static str, files: &[(&str, String)]) -> Repo {
    let manifest = format!("[package]\nname = \"{name}\"\n");
    let mut all = vec![
        ("Cargo.toml".to_owned(), manifest),
        ("src/main.rs".to_owned(), "fn main() {}\n".to_owned()),
    ];
    all.extend(
        files
            .iter()
            .map(|(path, text)| (format!("src/{path}"), text.clone())),
    );
    let all: Vec<(&str, &str)> = all.iter().map(|(path, text)| (&**path, &**text)).collect();
    Repo::new("shop", &all)
}

/// The ids of the parts of each box of `plan` that has some.
fn tree<'p>(plan: &'p Plan) -> BTreeMap<&'p str, Vec<&'p str>> {
    let ids = |parts: &'p Vec<Part>| parts.iter().map(|part| part.named.id.as_str()).collect();
    let boxes = plan.parts.iter();
    boxes.map(|(id, parts)| (id.as_str(), ids(parts))).collect()
}

/// What the part `id` of `plan` owns.
fn part<'p>(plan: &'p Plan, id: &str) -> &'p [String] {
    let mut parts = plan.parts.values().flatten();
    let part = parts.find(|part| part.named.id == id);
    &part.unwrap_or_else(|| panic!("no part {id}")).owns
}

#[test]
fn each_module_right_under_the_source_is_a_part_and_an_entry_is_none() {
    let repo = crate_of(
        "big",
        &[
            ("lib.rs", types("", 1)),
            ("tests.rs", types("", 1)),
            ("utils/text.rs", types("", 20)),
            ("chat.rs", types("", 3)),
            (
                "chat/turn.rs",
                types(
                    "use crate::routes::T0;\nuse super::super::utils::text::T1;\n",
                    3,
                ),
            ),
            ("routes.rs", types("use crate::store::T0;\n", 3)),
            ("store.rs", types("", 3)),
        ],
    );
    let plan = repo.ruled();
    // A folder is a part whatever it is called, a file that is a module
    // is one, and what enters the crate or tests it stays the crate's.
    assert_eq!(
        tree(&plan),
        BTreeMap::from([(
            "big",
            vec!["big_chat", "big_routes", "big_store", "big_utils"]
        )])
    );
    assert_eq!(part(&plan, "big_chat"), ["src/chat", "src/chat.rs"]);
    assert_eq!(part(&plan, "big_routes"), ["src/routes.rs"]);
    assert_eq!(owns(&plan, "big"), ["."]);
    assert_eq!(
        lines(&plan),
        [
            "big_chat -> big_routes",
            "big_chat -> big_utils",
            "big_routes -> big_store"
        ]
    );
    let written = repo.sound(&json!({}));
    let parts = &written[".ael/parts/big.k"];
    assert!(
        parts.contains(
            "impl.Bind(ref.component(\"big_chat\")) { owns = [impl.glob(\"src/chat/**\"), \
             impl.glob(\"src/chat.rs\")] }"
        ),
        "{parts}"
    );
    assert!(
        parts.contains(
            "impl.Bind(ref.component(\"big_routes\")) { owns = [impl.glob(\"src/routes.rs\")] }"
        ),
        "{parts}"
    );
    assert!(parts.contains(
        "ael.Use(ref.component(\"big_store\")) { purpose = \"Big routes uses Big store.\" }"
    ));
}

#[test]
fn every_module_is_a_part_however_many_and_a_box_whose_parts_hang_together_is_told() {
    let wide = |uses: fn(usize) -> String| {
        let files = (0..17).map(|nth| (format!("m{nth:02}/one.rs"), types(&uses(nth), 2)));
        let files: Vec<(String, String)> = files.collect();
        let files: Vec<(&str, String)> = files
            .iter()
            .map(|(path, text)| (&**path, text.clone()))
            .collect();
        crate_of("wide", &files)
    };
    let peers = wide(|_| String::new());
    let asked = told::facts(&peers.facts(), &Ok(peers.ruled()));
    assert!(!asked.contains("independent peers"), "{asked}");

    let repo = wide(|nth| format!("use crate::m{:02}::one::T0;\n", (nth + 1) % 17));
    let plan = repo.ruled();
    assert_eq!(plan.parts["wide"].len(), 17);
    assert_eq!(plan.parts["wide"][16].named.id, "wide_m16");
    let asked = told::facts(&repo.facts(), &Ok(plan));
    assert!(
        asked.contains(
            "`wide` has 17 modules right under it, and a part for each, which are no independent \
             peers but import one another. That is true of the code, and the map is as the code \
             is: it is left as it is, no part is left out to hide it, and nothing in the \
             meaning makes it go away. Tell the human."
        ),
        "{asked}"
    );
}

#[test]
fn a_part_of_many_types_has_parts_of_its_own_and_a_file_stays_whole() {
    let repo = crate_of(
        "big",
        &[
            ("map/ael/read.rs", types("use crate::large::T0;\n", 20)),
            ("map/layout.rs", types("use super::ael::read::T0;\n", 20)),
            ("large.rs", types("", 30)),
            ("small.rs", types("", 1)),
        ],
    );
    let plan = repo.ruled();
    assert_eq!(
        tree(&plan),
        BTreeMap::from([
            ("big", vec!["big_large", "big_map", "big_small"]),
            ("big_map", vec!["big_map_ael", "big_map_layout"]),
        ])
    );
    // A line is from the deepest part to the deepest, and none between
    // a part and one it is inside of.
    assert_eq!(
        lines(&plan),
        ["big_map_ael -> big_large", "big_map_layout -> big_map_ael"]
    );
    let written = repo.sound(&json!({}));
    assert_eq!(written, repo.sound(&json!({})));
    let inner = &written[".ael/parts/big_map.k"];
    assert!(
        inner.contains("ael.Component(\"big_map_ael\") {\n    parent = ref.component(\"big_map\")"),
        "{inner}"
    );
    assert!(
        inner.contains("impl.glob(\"src/map/layout.rs\")"),
        "{inner}"
    );
    let asked = told::facts(&repo.facts(), &Ok(plan));
    assert!(
        asked.contains(
            "`big`: 5 source files, 71 types\n  - `big_large`: src/large.rs; 1 source files, 30 \
             types\n  - `big_map`: src/map; 2 source files, 40 types\n    - `big_map_ael`: \
             src/map/ael; 1 source files, 20 types\n    - `big_map_layout`: src/map/layout.rs; 1 \
             source files, 20 types\n    imports: layout → ael 1\n  - `big_small`: src/small.rs; \
             1 source files, 1 types\n  imports: map → large 1\n"
        ),
        "{asked}"
    );
}

/// A crate of few types with a file and a folder of two files.
fn small() -> Repo {
    crate_of(
        "small",
        &[
            ("menu.rs", types("", 1)),
            ("orders/paid.rs", types("", 1)),
            ("orders/open.rs", types("use super::paid::T0;\n", 1)),
        ],
    )
}

#[test]
fn the_meaning_splits_a_box_the_rules_left_whole_by_its_modules() {
    let repo = small();
    let plan = repo.ruled();
    assert_eq!(tree(&plan), BTreeMap::new());
    let asked = told::facts(&repo.facts(), &Ok(plan));
    assert!(
        asked.contains(
            "is true of the code, so tell the human, and nothing in the meaning makes it go \
             away.\n- `small`: 2 modules, 4 source files, 3 types\n"
        ),
        "{asked}"
    );
    let plan = repo.plan(&json!({ "split": ["small"] }), true).unwrap();
    assert_eq!(
        tree(&plan),
        BTreeMap::from([("small", vec!["small_menu", "small_orders"])])
    );
    let deeper = json!({ "split": ["small", "small_orders"] });
    let plan = repo.plan(&deeper, true).unwrap();
    assert_eq!(
        tree(&plan)["small_orders"],
        ["small_orders_open", "small_orders_paid"]
    );
    assert_eq!(lines(&plan), ["small_orders_open -> small_orders_paid"]);

    let flat = json!({ "split": ["small", "small_menu", "shop"] });
    let problems = repo.plan(&flat, true).unwrap_err();
    assert_eq!(
        problems,
        [
            "`split[1]` names `small_menu`, which has no module under it: a box is split into a \
             part for each of its modules, and one module, as one file or one flat folder, \
             stays whole. Where `show_map` tells of several responsibilities in it, nothing in \
             the meaning makes that go away. Tell the human, and take `small_menu` out of \
             `split`",
            "`split[2]` names \"shop\", which is no id of a container, of a library that is a \
             box or of a part. The nearest are: small, small_menu, small_orders",
        ]
    );
}

#[test]
fn the_meaning_names_a_part_by_the_id_the_rules_gave_it() {
    let repo = small();
    let said = json!({
        "split": ["small"],
        "parts": { "small_menu": { "title": "Menu", "statement": "Menu keeps what is sold." } },
    });
    let plan = repo.plan(&said, true).unwrap();
    assert_eq!(plan.title("small_menu"), "Menu");
    let written = repo.written(&said);
    assert!(written[".ael/parts/small.k"].contains("statement = \"Menu keeps what is sold.\""));

    // A part has a title and a statement, as every box has.
    let problems = repo.problems(&said);
    let has = |start: &str| problems.iter().any(|problem| problem.starts_with(start));
    assert!(
        has("`parts.small_orders.title` is missing: say the title of the part `small_orders`"),
        "{problems:#?}"
    );
    assert!(!has("`parts.small_menu."), "{problems:#?}");

    let unknown = json!({ "split": ["small"], "parts": { "small_stock": {} } });
    assert_eq!(
        repo.plan(&unknown, true).unwrap_err(),
        [
            "`parts.small_stock` names \"small_stock\", which is no part's id. The nearest are: \
          small_menu, small_orders"
        ]
    );
    let grouped = json!({ "parts": { "small": [{ "folders": ["src/orders"] }] } });
    let unread = repo.plan(&grouped, true).unwrap_err();
    assert!(
        unread[0].starts_with("the meaning does not read: "),
        "{unread:#?}"
    );
}

#[test]
fn a_library_that_is_a_box_has_parts_with_lines_between_them() {
    let mut repo = kitted(true);
    let files = [
        (
            "crates/kit/src/lib.rs",
            "pub mod ink;\npub mod paper;\n".to_owned(),
        ),
        ("crates/kit/src/paper.rs", types("", 20)),
        (
            "crates/kit/src/ink.rs",
            types("use crate::paper::T0;\n", 10),
        ),
    ];
    repo.files
        .extend(files.map(|(path, text)| (path.to_owned(), text)));
    let plan = repo.plan(&kit_is_a_box(), true).unwrap();
    assert_eq!(tree(&plan)["kit"], ["kit_ink", "kit_paper"]);
    let of_kit: Vec<String> = lines(&plan)
        .into_iter()
        .filter(|line| line.contains("kit"))
        .collect();
    // A part of a container uses the library, and never a part of it.
    assert_eq!(
        of_kit,
        [
            "kit_ink -> kit_paper",
            "shopd_orders -> kit",
            "till_orders -> kit"
        ]
    );
    let written = repo.sound(&kit_is_a_box());
    assert!(written[".ael/libraries.k"].contains("impl.glob(\"crates/kit/**\")"));
    let parts = &written[".ael/parts/kit.k"];
    assert!(
        parts.contains("ael.Component(\"kit_ink\") {\n    parent = ref.component(\"kit\")"),
        "{parts}"
    );
    assert!(
        parts.contains("impl.glob(\"crates/kit/src/paper.rs\")"),
        "{parts}"
    );
}

#[test]
fn what_a_split_container_owns_beside_its_source_is_a_part_whole() {
    let mut files: Vec<(String, String)> =
        vec![
        ("Cargo.toml".to_owned(), "[workspace]\nmembers = [\"crates/*\"]\n".to_owned()),
        (
            "crates/shopd/Cargo.toml".to_owned(),
            "[package]\nname = \"shopd\"\n\n[dependencies]\nshop-thin = { path = \"../thin\" }\n"
                .to_owned(),
        ),
        ("crates/shopd/build.rs".to_owned(), "fn main() {}\n".to_owned()),
        ("crates/shopd/src/main.rs".to_owned(), "fn main() {}\n".to_owned()),
        ("crates/shopd/src/bin/shop-tool.rs".to_owned(), "fn main() {}\n".to_owned()),
        ("crates/shopd/src/orders.rs".to_owned(), types("use shop_thin::T0;\n", 15)),
        ("crates/shopd/src/menu.rs".to_owned(), types("", 15)),
        ("crates/shopd/plugins/shelf.js".to_owned(), "export class Shelf {}\n".to_owned()),
        ("crates/thin/Cargo.toml".to_owned(), "[package]\nname = \"shop-thin\"\n".to_owned()),
        ("crates/thin/src/lib.rs".to_owned(), types("", 1)),
    ];
    files.sort();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (&**path, &**text))
        .collect();
    let repo = Repo::new("shop", &files);
    let helper = json!({
        "roles": [{
            "key": "crates/shopd/src/bin/shop-tool.rs",
            "role": { "part_of": "crates/shopd" },
            "why": "the daemon starts it",
        }],
    });
    let plan = repo.plan(&helper, true).unwrap();
    // What `src/bin` holds enters the crate, and is no module of it.
    // The package the container alone links, and the folder beside its
    // `src`, are in no module of its source, so each is a part.
    assert_eq!(
        tree(&plan),
        BTreeMap::from([(
            "shopd",
            vec![
                "shopd_plugins",
                "shopd_menu",
                "shopd_orders",
                "shopd_shop_thin"
            ]
        )])
    );
    assert_eq!(part(&plan, "shopd_shop_thin"), ["crates/thin"]);
    assert_eq!(part(&plan, "shopd_plugins"), ["crates/shopd/plugins"]);
    assert_eq!(owns(&plan, "shopd"), ["crates/shopd"]);
    assert_eq!(lines(&plan), ["shopd_orders -> shopd_shop_thin"]);
    let written = repo.sound(&helper);
    assert!(
        written[".ael/containers.k"].contains(
            "impl.Bind(ref.component(\"shopd\")) { owns = [impl.glob(\"crates/shopd/**\")] }"
        ),
        "{}",
        written[".ael/containers.k"]
    );
}

#[test]
fn a_container_of_many_types_has_a_part_for_each_folder_with_the_lines_its_imports_say() {
    let mut files: Vec<(String, String)> = Vec::new();
    for nth in 0..25 {
        files.push((
            format!("orders/o{nth}.rs"),
            "pub struct Order;\n".to_owned(),
        ));
        let uses = "use crate::orders::Order;\npub struct Menu(Order);\n".to_owned();
        files.push((format!("menu/m{nth}.rs"), uses));
    }
    let files: Vec<(&str, String)> = files
        .iter()
        .map(|(path, text)| (&**path, text.clone()))
        .collect();
    let repo = crate_of("big", &files);
    let plan = repo.ruled();
    assert_eq!(tree(&plan)["big"], ["big_menu", "big_orders"]);
    assert_eq!(lines(&plan), ["big_menu -> big_orders"]);
    let written = repo.written(&json!({}));
    assert!(written[".ael/parts/big.k"].contains(
        "impl.Bind(ref.component(\"big_menu\")) { owns = [impl.glob(\"src/menu/**\")] }"
    ));
}

/// Two programs, each of a file and a folder of two files, that link
/// one library of their own and import nothing of it.
fn pair() -> Repo {
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\n\n[dependencies]\nkit = {{ path = \"../kit\" }}\n")
    };
    let mut files: Vec<(String, String)> = vec![
        (
            "Cargo.toml".to_owned(),
            "[workspace]\nmembers = [\"crates/*\"]\n".to_owned(),
        ),
        (
            "crates/kit/Cargo.toml".to_owned(),
            "[package]\nname = \"kit\"\n".to_owned(),
        ),
        ("crates/kit/src/lib.rs".to_owned(), types("", 1)),
    ];
    for program in ["shopd", "till"] {
        files.push((format!("crates/{program}/Cargo.toml"), manifest(program)));
        files.push((
            format!("crates/{program}/src/main.rs"),
            "fn main() {}\n".to_owned(),
        ));
        files.push((format!("crates/{program}/src/menu.rs"), types("", 1)));
        files.push((format!("crates/{program}/src/orders/paid.rs"), types("", 1)));
        let open = types("use super::paid::T0;\n", 1);
        files.push((format!("crates/{program}/src/orders/open.rs"), open));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (&**path, &**text))
        .collect();
    Repo::new("shop", &files)
}

/// The meaning that splits the two programs of [`pair`] and the folder
/// of each, with `more` said beside.
fn paired(more: &serde_json::Value) -> serde_json::Value {
    let mut said = json!({ "split": ["shopd", "shopd_orders", "till", "till_orders"] });
    said.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    said
}

#[test]
fn the_meaning_draws_a_line_between_parts_that_the_scan_did_not_see() {
    let repo = pair();
    let said = paired(&json!({
        "uses": [
            { "from": "shopd_menu", "to": "shopd_orders_paid", "evidence": "crates/shopd/src/menu.rs:1" },
            // A file of a part inside the part is its evidence too.
            { "from": "shopd_orders", "to": "shopd_menu", "purpose": "Orders prices by the menu.", "evidence": "crates/shopd/src/orders/open.rs" },
            // A line the rules drew takes the purpose said, and is one line still.
            { "from": "shopd_orders_open", "to": "shopd_orders_paid", "purpose": "Open orders become paid.", "evidence": "crates/shopd/src/orders/open.rs:1" },
        ],
    }));
    let plan = repo.plan(&said, true).unwrap();
    assert_eq!(
        lines(&plan),
        [
            "shopd_orders_open -> shopd_orders_paid",
            "till_orders_open -> till_orders_paid",
            "shopd_menu -> shopd_orders_paid",
            "shopd_orders -> shopd_menu",
        ]
    );
    let written = repo.sound(&said);
    let parts = &written[".ael/parts/shopd.k"];
    assert!(
        parts.contains(
            "ael.Component(\"shopd_menu\") {\n    parent = ref.component(\"shopd\")\n    title \
             = \"Shopd menu\"\n    statement = \"Shopd menu is a part of Shopd that Cox drafted \
             from the files of the repository and nobody has described yet.\"\n    uses = \
             [ael.Use(ref.component(\"shopd_orders_paid\")) { purpose = \"Shopd menu uses Shopd \
             orders paid.\" }]"
        ),
        "{parts}"
    );
    assert!(
        parts.contains("purpose = \"Orders prices by the menu.\""),
        "{parts}"
    );
    let inner = &written[".ael/parts/shopd_orders.k"];
    assert!(
        inner.contains("purpose = \"Open orders become paid.\""),
        "{inner}"
    );
}

#[test]
fn a_line_of_uses_to_a_library_that_is_a_box_puts_it_inside_the_container() {
    let repo = pair();
    let boxed = json!({
        "roles": [{ "key": "crates/kit", "role": "shared_library", "why": "it has a structure of its own" }],
    });
    // No file of the programs imports the library.
    let unheld = repo.plan(&paired(&boxed), true).unwrap_err();
    assert!(
        unheld[0].contains("no part of a container imports it"),
        "{unheld:#?}"
    );
    let mut said = paired(&boxed);
    said["uses"] = json!([
        { "from": "shopd_menu", "to": "kit", "evidence": "crates/shopd/src/menu.rs" },
    ]);
    let plan = repo.plan(&said, true).unwrap();
    assert!(
        lines(&plan).contains(&"shopd_menu -> kit".to_owned()),
        "{:?}",
        lines(&plan)
    );
    let written = repo.sound(&said);
    assert!(written[".ael/parts/shopd.k"].contains("ael.Use(ref.component(\"kit\"))"));
}

#[test]
fn what_is_wrong_with_a_line_of_uses_is_told_with_what_to_say_instead() {
    let repo = pair();
    let at = "crates/shopd/src/menu.rs:1";
    let said = paired(&json!({
        "uses": [
            { "from": "shopd_stock", "to": "shopd_menu", "evidence": at },
            { "from": "shopd_menu", "to": "shopd_stock", "evidence": at },
            { "from": "shopd_menu", "to": "till_menu", "evidence": at },
            { "from": "shopd_orders_open", "to": "shopd_orders", "evidence": "crates/shopd/src/orders/open.rs" },
            { "from": "shopd_menu", "to": "shopd_orders" },
            { "from": "shopd_menu", "to": "shopd_orders", "evidence": "crates/shopd/src/orders/paid.rs:1" },
            { "from": "shopd_menu", "to": "shopd_orders", "evidence": "crates/shopd/src/menu.rs:9" },
            { "from": "shopd_menu", "to": "shopd_orders", "evidence": "crates/shopd/src/main.rs" },
        ],
        "lines": [{ "from": "shopd_menu", "to": "till", "evidence": at }],
    }));
    let problems = repo.plan(&said, true).unwrap_err();
    assert_eq!(
        problems,
        [
            "`lines[0].from` names `shopd_menu`, which is a part: a line of `lines` is between \
             containers, stores and what is around the system. A line between parts that the \
             scan did not see is said in `uses`, with its `evidence`",
            "`uses[0].from` names \"shopd_stock\", which is no part's id. The nearest are: \
             shopd_menu, shopd_orders, shopd_orders_open, shopd_orders_paid, till_menu, \
             till_orders",
            "`uses[1].to` names \"shopd_stock\", which is no part's id, and no id of a library \
             that is a box. The nearest are: shopd_menu, shopd_orders, shopd_orders_open, \
             shopd_orders_paid, till_menu, till_orders",
            "`uses[2]` is from `shopd_menu`, a part of `shopd`, to `till_menu`, a part of \
             `till`: a line of `uses` is between two parts of one container or of one library. \
             Between two containers it is a line of `lines`, from the one container to the \
             other",
            "`uses[3]` is from `shopd_orders_open` to `shopd_orders`, and one of the two is the \
             other or inside it: a part uses what it is inside of with no line. Name the two \
             parts that are apart, each the deepest that owns the code",
            "`uses[4].evidence` is missing: a line of `uses` is drawn for a use found in the \
             code, so name the file of `shopd_menu` that makes it, as \"path\" or \"path:line\"",
            "`uses[5].evidence` is crates/shopd/src/orders/paid.rs, which is the code of the \
             part `shopd_orders_paid`, and none of `shopd_menu`: the evidence of a line is in a \
             file its starting end owns, so draw the line from the part that owns the file, or \
             name the file of `shopd_menu` that makes the use",
            "`uses[6].evidence` names line 9 of crates/shopd/src/menu.rs, which has 1 lines",
            "`uses[7].evidence` is crates/shopd/src/main.rs, which is no part's, and none of \
             `shopd_menu`: the evidence of a line is in a file its starting end owns, so draw \
             the line from the part that owns the file, or name the file of `shopd_menu` that \
             makes the use",
        ]
    );
}
