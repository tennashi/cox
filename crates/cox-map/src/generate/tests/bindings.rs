//! What a module binds to what holds functions, each a card as a function
//! is; the members of what cards hold and hand out; and the lines that only
//! pass names on.

use super::functions::{cards, lines};
use super::*;

/// The file at `path`, whose `text` has each name the index has a symbol of
/// between `<<` and `>>`, before the symbols: as `<<draw store.ts/draw().>>`,
/// or `<<draw draw().>>` of the file's own, `<<Tab ~1>>` of a local symbol,
/// and with a `=` before the symbol where the file defines it, or `==` where
/// the index gives the lines of the definition too, as it does those of a
/// function.
fn indexed(path: &str, text: &str) -> File {
    let symbol = |of: &str| {
        if let Some(local) = of.strip_prefix('~') {
            return format!("local {local}");
        }
        let ends = [".ts/", ".tsx/"].map(|end| Some(of.find(end)? + end.len()));
        let end = ends.into_iter().flatten().next();
        let (file, name) = end.map_or_else(
            || (path.to_owned(), of),
            |end| (format!("src/{}", &of[..end - 1]), &of[end..]),
        );
        let (folder, file) = file.rsplit_once('/').unwrap();
        format!("scip-typescript npm shop 1.0.0 {folder}/`{file}`/{name}")
    };
    let mut plain = String::new();
    let mut marks = Vec::new();
    for (line, text) in text.lines().enumerate() {
        let mut rest = text;
        let mut start = 0;
        while let Some((before, after)) = rest.split_once("<<") {
            let (mark, after) = after.split_once(">>").unwrap();
            let (word, symbols) = mark.split_once(' ').unwrap();
            start += before.len();
            plain.extend([before, word]);
            for symbol in symbols.split(' ') {
                marks.push((line, (start, start + word.len()), symbol));
            }
            start += word.len();
            rest = after;
        }
        plain.extend([rest, "\n"]);
    }
    let mut file = File::new(path, plain.trim_end());
    let number = |number: usize| i32::try_from(number).unwrap();
    file.occurrences.push(Occurrence {
        range: vec![0, 0, 0],
        symbol: symbol(""),
        symbol_roles: role::DEFINITION,
        ..Occurrence::default()
    });
    for (line, (start, end), of) in marks {
        let of_name = of.trim_start_matches('=');
        let spanned = of.starts_with("==").then(|| {
            let last = ends(&file.lines, line);
            [line, 0, last, file.lines[last].len()].map(number).to_vec()
        });
        file.occurrences.push(Occurrence {
            range: [line, start, end].map(number).to_vec(),
            symbol: symbol(of_name),
            symbol_roles: i32::from(of.starts_with('=')) * role::DEFINITION,
            enclosing_range: spanned.unwrap_or_default(),
            ..Occurrence::default()
        });
    }
    file
}

/// The line on which each bracket that `line` opens is closed.
fn ends(lines: &[String], line: usize) -> usize {
    let mut open = 0;
    let of = |line: &String| {
        let count = |of: &[char]| i32::try_from(line.matches(of).count()).unwrap();
        count(&['(', '{', '[']) - count(&[')', '}', ']'])
    };
    let mut ends = lines[line..].iter().position(|line| {
        open += of(line);
        open <= 0
    });
    line + ends.take().unwrap()
}

/// The map of `files`, each under `src/` and in the box of its folder's
/// name, or its own.
pub(super) fn mapped(files: &[(&str, &str)]) -> Generated {
    let (index, boxes) = shop(files);
    generated(&boxes, &index)
}

fn shop(files: &[(&str, &str)]) -> (Index, Boxes) {
    let indexed = files
        .iter()
        .map(|(path, text)| indexed(&format!("src/{path}"), text));
    let indexed: Vec<File> = indexed.collect();
    let mut owned: BTreeMap<&str, String> = BTreeMap::new();
    for (path, _) in files {
        let name = path.split(['/', '.']).next().unwrap();
        let folder = if path.contains('/') { name } else { *path };
        owned.insert(name, format!("src/{folder}"));
    }
    let owned: Vec<(&str, [&str; 1])> = (owned.iter())
        .map(|(owner, file)| (*owner, [file.as_str()]))
        .collect();
    let mut along = -300;
    let placed = owned.iter().map(|(owner, files)| {
        along += 300;
        (*owner, &files[..], [along, 0])
    });
    let placed: Vec<(&str, &[&str], [i32; 2])> = placed.collect();
    (
        index(&indexed),
        one_level("shop", [0, 0, 3000, 400], &placed),
    )
}

/// The card `id`, from the folder of the sources, as `card.ts::Card`.
pub(super) fn card<'m>(map: &'m Generated, id: &str) -> &'m FreeFunction {
    let id = format!("shop/src/{id}");
    let known = || map.functions.keys().collect::<Vec<_>>();
    (map.functions.get(&id)).unwrap_or_else(|| panic!("no {id} among {:?}", known()))
}

/// What the card `id` says it is.
fn said<'m>(map: &'m Generated, id: &str) -> &'m str {
    let node = &map.nodes[&format!("shop/src/{id}")];
    assert_eq!(node.kind, NodeKind::Function);
    node.code.as_deref().unwrap()
}

/// The names of the fields and of the functions of the card `id`.
fn members<'m>(map: &'m Generated, id: &str) -> (Vec<&'m str>, Vec<&'m str>) {
    let card = card(map, id);
    let fields = card.fields.iter().map(|field| field.name.as_str());
    let functions = card.functions.iter();
    let functions = functions.map(|function| function.name.as_str());
    (fields.collect(), functions.collect())
}

/// What `function` calls, by key, from the folder of the sources.
fn calls(function: &Function) -> Vec<&str> {
    let keys = function.calls.iter().filter_map(|call| call.key.as_deref());
    keys.map(short).collect()
}

/// Where `uses` are, each in what, of which node.
fn users(uses: &[Use]) -> Vec<String> {
    let of = |used: &Use| {
        let node = used.node.as_deref().map_or("none", short);
        format!("{} of {node}", used.within)
    };
    uses.iter().map(of).collect()
}

/// `id` from the folder of the sources.
fn short(id: &str) -> &str {
    id.strip_prefix("shop/src/").unwrap_or(id)
}

const STORE: (&str, &str) = (
    "store.ts",
    "export function <<list ==list().>>() {}\n\
     export function <<add ==add().>>() {}",
);

#[test]
fn a_name_bound_to_what_a_call_makes_of_a_function_is_a_card() {
    let map = mapped(&[
        (
            "card.tsx",
            "import { memo } from \"react\";\n\
             export const <<Card =Card.>> = <<memo ~1>>(() => <p>{<<list store.ts/list().>>()}</p>);\n\
             const <<Row =Row.>> = memo(<<Plain Plain().>>, \"row\");\n\
             function <<Plain ==Plain().>>() { <<add store.ts/add().>>(); }",
        ),
        (
            "page.tsx",
            "export const <<Page ==Page.>> = () => <<<Card card.tsx/Card.>> />;",
        ),
        STORE,
    ]);
    assert_eq!(
        cards(&map, "card"),
        [
            "shop/src/card.tsx::Card",
            "shop/src/card.tsx::Plain",
            "shop/src/card.tsx::Row"
        ]
    );
    assert_eq!(said(&map, "card.tsx::Card"), "binding");
    let card_ = &card(&map, "card.tsx::Card").function;
    assert_eq!((card_.line, card_.sig.as_str()), (2, "memo(...)"));
    // What the function in it calls, it does, and no file or box.
    assert_eq!(calls(card_), ["store.ts::list"]);
    let list = &card(&map, "store.ts::list").function;
    assert_eq!(users(&list.uses), ["Card of card.tsx::Card"]);
    // One that is given a function by its name leads to that.
    let row = &card(&map, "card.tsx::Row").function;
    assert_eq!(row.sig, "memo(Plain, \"row\")");
    assert_eq!(calls(row), ["card.tsx::Plain"]);
    let level = lines(&map, "card");
    let line = |from, to| (from, to, false);
    assert!(level.contains(&line("shop/src/card.tsx::Row", "shop/src/card.tsx::Plain")));
    assert!(level.contains(&line("page", "shop/src/card.tsx::Card")));
    assert_eq!(map.levels["card"].entered, ["shop/src/card.tsx::Card"]);
}

#[test]
fn a_name_bound_to_what_holds_no_function_is_no_card() {
    let map = mapped(&[
        (
            "limits.ts",
            "export const <<LIMITS =LIMITS.>> = { most: 3, of: [\"a\"], in: { least: 1 } };\n\
             export const <<shape =shape.>> = made({ most: 3 }, <<LIMITS LIMITS.>>);\n\
             export const <<first =first.>> = <<list store.ts/list().>>();\n\
             export let <<changed =changed.>> = memo(() => 1);\n\
             export const <<limit ==limit().>> = () => 1;",
        ),
        STORE,
    ]);
    assert_eq!(cards(&map, "limits"), ["shop/src/limits.ts::limit"]);
    assert_eq!(said(&map, "limits.ts::limit"), "function");
    assert_eq!(members(&map, "limits.ts::limit"), (vec![], vec![]));
}

#[test]
fn the_options_a_call_is_given_are_the_members_of_what_it_is_bound_to() {
    let map = mapped(&[
        (
            "route.tsx",
            "export const <<Route =Route.>> = <<make ~1>>(\"/shop\")({\n  \
               <<beforeLoad =beforeLoad0:>>: async () => { <<list store.ts/list().>>(); },\n  \
               <<component =component0:>>: <<Page Page.>>,\n  \
               <<retry =retry0:>>: { <<most =most0:>>: 3 },\n\
             });\n\
             const <<Page ==Page.>> = () => { <<Route Route.>>.use(); };",
        ),
        STORE,
    ]);
    let route = card(&map, "route.tsx::Route");
    assert_eq!(said(&map, "route.tsx::Route"), "binding");
    let sig = "make(\"/shop\")({ beforeLoad, component, retry })";
    assert_eq!(route.function.sig, sig);
    assert_eq!(
        members(&map, "route.tsx::Route"),
        (vec!["retry", "retry.most"], vec!["beforeLoad", "component"])
    );
    // What is in it is its own, and of the member it is in.
    assert_eq!(
        calls(&route.function),
        ["store.ts::list", "route.tsx::Page"]
    );
    let load = &route.functions[0];
    assert_eq!(short(&load.key), "route.tsx::Route::beforeLoad");
    assert_eq!((load.file.as_str(), load.line), ("src/route.tsx", 2));
    assert_eq!(load.sig, "beforeLoad: async () =>");
    assert_eq!(calls(load), ["store.ts::list"]);
    let retry = &route.fields[0];
    assert_eq!(short(&retry.key), "route.tsx::Route.retry");
    assert_eq!((retry.sig.as_str(), &retry.file), ("{ most }", &None));
    let list = &card(&map, "store.ts::list").function;
    assert_eq!(users(&list.uses), ["Route of route.tsx::Route"]);
}

#[test]
fn a_component_is_a_card_with_the_parts_put_on_it() {
    let map = mapped(&[
        (
            "list.tsx",
            "const <<Root ==Root.>> = () => <ul />;\n\
             const <<Item ==Item.>> = () => <li />;\n\
             export const <<List =List.>> = Object.assign(<<Root Root.>>, {\n  \
               <<Root Root. =Root0:>>,\n  \
               <<Item Item. =Item0:>>,\n  \
               <<Portal ~4 =Portal0:>>,\n\
             });",
        ),
        (
            "page.tsx",
            "export function <<Page ==Page().>>() {\n  \
               return <<<List list.tsx/List.>>.<<Item list.tsx/Item0:>> />;\n\
             }",
        ),
    ]);
    let list = card(&map, "list.tsx::List");
    assert_eq!(
        list.function.sig,
        "Object.assign(Root, { Root, Item, Portal })"
    );
    // What the index does not tell of is no function for certain.
    assert_eq!(
        members(&map, "list.tsx::List"),
        (vec!["Portal"], vec!["Root", "Item"])
    );
    assert_eq!(users(&list.functions[1].uses), ["Page of page.tsx::Page"]);
    assert_eq!(calls(&list.functions[1]), ["list.tsx::Item"]);
    let page = &card(&map, "page.tsx::Page").function;
    assert_eq!(calls(page), ["list.tsx::List::Item", "list.tsx::List"]);
    let names: Vec<&str> = page.calls.iter().map(|call| call.name.as_str()).collect();
    assert_eq!(names, ["List::Item", "tsx::List"]);
}

#[test]
fn an_object_of_functions_is_a_card_with_each_as_a_member() {
    let map = mapped(&[
        (
            "model.ts",
            "/** The shop. */\n\
             export const <<model =model.>> = {\n  \
               <<name =name0:>>: \"Shop\",\n  \
               <<orders =orders0:>>: {\n    \
                 <<useAll =useAll0:>>: () => <<list store.ts/list().>>(),\n    \
                 <<add =add0:>>() { <<add store.ts/add().>>(); },\n  \
               },\n  \
               ...<<shared shared.>>,\n\
             } as const;\n\
             const <<shared =shared.>> = { <<name =name1:>>: \"\", <<reset =reset0:>>: () => {} };",
        ),
        (
            "page.ts",
            "import { <<model model.ts/model.>> } from <<\"./model\" model.ts/>>;\n\
             export function <<page ==page().>>() {\n  \
               <<model model.ts/model.>>.<<orders model.ts/orders0:>>.<<useAll model.ts/useAll0:>>();\n\
             }\n\
             <<model model.ts/model.>>.<<orders model.ts/orders0:>>.<<add model.ts/add0:>>();",
        ),
        STORE,
    ]);
    assert_eq!(said(&map, "model.ts::model"), "object");
    let model = card(&map, "model.ts::model");
    assert_eq!(model.function.sig, "{ name, orders, ... }");
    // Of two of one name, the last.
    assert_eq!(
        members(&map, "model.ts::model"),
        (
            vec!["orders", "name"],
            vec!["orders.useAll", "orders.add", "reset"]
        )
    );
    assert_eq!(model.fields[0].sig, "{ useAll, add }");
    // Each is used where it is named, by a function, or as a file is loaded.
    let [all, add, _] = &model.functions[..] else {
        panic!("{:?}", model.functions);
    };
    assert_eq!(users(&all.uses), ["page of page.ts::page"]);
    assert_eq!(users(&add.uses), ["page.ts of page"]);
    assert_eq!(calls(all), ["store.ts::list"]);
    let detail = serde_json::to_value(map.detail("shop/src/model.ts::model")).unwrap();
    let function = &detail["function"];
    assert_eq!(function["key"], "shop/src/model.ts::model");
    let key = "shop/src/model.ts::model.orders";
    assert_eq!(function["fields"][0]["key"], key);
    assert!(function["fields"][0].get("file").is_none());
    let key = "shop/src/model.ts::model::orders.useAll";
    assert_eq!(function["functions"][0]["key"], key);
    assert_eq!(
        map.member_card(key).unwrap().id(),
        "shop/src/model.ts::model"
    );
    // One without members has no word of them.
    let list = serde_json::to_value(map.detail("shop/src/store.ts::list")).unwrap();
    assert!(list["function"].get("functions").is_none());
}

#[test]
fn what_a_file_exports_without_a_name_is_a_card_by_default() {
    let of = |value: &str| {
        let text = format!("/** Draws it. */\nexport default {value};");
        mapped(&[
            ("draw.ts", &text),
            (
                "page.ts",
                "import <<draw ~1>> from <<\"./draw\" draw.ts/>>;\n\
                 export function <<page ==page().>>() { <<draw ~1>>(); }",
            ),
            STORE,
        ])
    };
    for (value, kind, sig) in [
        (
            "async (at) => { <<list store.ts/list().>>(); }",
            "function",
            "async (at) =>",
        ),
        (
            "memo(() => <<list store.ts/list().>>())",
            "binding",
            "memo(...)",
        ),
        (
            "{ <<fetch =fetch0:>>: () => <<list store.ts/list().>>() }",
            "object",
            "{ fetch }",
        ),
    ] {
        let map = of(value);
        assert_eq!(said(&map, "draw.ts::default"), kind);
        let default = &card(&map, "draw.ts::default").function;
        assert_eq!((default.sig.as_str(), default.line), (sig, 2));
        assert_eq!(default.doc, "Draws it.");
        assert_eq!(calls(default), ["store.ts::list"]);
        assert_eq!(users(&default.uses), ["page of page.ts::page"]);
    }
    assert!(!of("{ at: 1 }").levels.contains_key("draw"));
}

/// A model, whose `use` answers its operations; the hook that hands them
/// on; and who uses each.
pub(super) fn handed_on() -> Generated {
    mapped(&[
        (
            "model.ts",
            "export const <<model =model.>> = {\n  \
               <<use =use0:>>: (<<deps =~1>>) => ({\n    \
                 <<detail =detail0:>>: { <<useAll =useAll0:>>: () => <<list store.ts/list().>>() },\n    \
                 <<remove =remove0:>>: () => <<add store.ts/add().>>(),\n  \
               }),\n\
             };",
        ),
        (
            "shop.ts",
            "import { <<model model.ts/model.>> } from <<\"./model\" model.ts/>>;\n\
             export const <<useShop ==useShop.>> = () => {\n  \
               const <<deps =~1>> = {};\n  \
               return <<model model.ts/model.>>.<<use model.ts/use0:>>(<<deps ~1>>);\n\
             };",
        ),
        (
            "page.ts",
            "export function <<page ==page().>>() {\n  \
               const { <<detail =~1 model.ts/detail0:>> } = <<useShop shop.ts/useShop.>>();\n  \
               <<detail ~1>>.<<useAll model.ts/useAll0:>>();\n\
             }",
        ),
        (
            "told.ts",
            "export function <<told ==told().>>(<<shop =~1>>) {\n  \
               <<shop ~1>>.<<remove model.ts/remove0:>>();\n\
             }",
        ),
        STORE,
    ])
}

#[test]
fn a_function_has_the_members_of_the_record_it_hands_out() {
    let map = handed_on();
    assert_eq!(said(&map, "shop.ts::useShop"), "function");
    assert_eq!(
        members(&map, "shop.ts::useShop"),
        (vec!["detail"], vec!["detail.useAll", "remove"])
    );
    // They are written where the model is.
    let shop = card(&map, "shop.ts::useShop");
    assert_eq!(shop.fields[0].file.as_deref(), Some("src/model.ts"));
    let all = &shop.functions[0];
    assert_eq!((all.file.as_str(), all.line), ("src/model.ts", 3));
    assert_eq!(calls(all), ["store.ts::list"]);
    // What a member answers is told after it.
    assert_eq!(
        members(&map, "model.ts::model"),
        (
            vec!["use().detail"],
            vec!["use", "use().detail.useAll", "use().remove"]
        )
    );
    // Its own code calls the member that answers it.
    assert_eq!(
        calls(&shop.function),
        ["model.ts::model::use", "model.ts::model"]
    );
}

#[test]
fn a_member_several_cards_hand_out_is_of_the_one_its_user_names() {
    let map = handed_on();
    let used = |id: &str, name: &str| {
        let card = card(&map, id);
        let fields = card.fields.iter().map(|field| (&field.name, &field.uses));
        let functions = card.functions.iter();
        let functions = functions.map(|function| (&function.name, &function.uses));
        let mut all = fields.chain(functions);
        let (_, uses) = all.find(|(of, _)| *of == name).unwrap();
        users(uses)
    };
    let page = ["page of page.ts::page"];
    assert_eq!(used("shop.ts::useShop", "detail"), page);
    assert_eq!(used("shop.ts::useShop", "detail.useAll"), page);
    assert_eq!(used("model.ts::model", "use().detail.useAll"), [""; 0]);
    // One that names neither has it of the one it is written in.
    let told = ["told of told.ts::told"];
    assert_eq!(used("model.ts::model", "use().remove"), told);
    assert_eq!(used("shop.ts::useShop", "remove"), [""; 0]);
}

#[test]
fn a_function_that_answers_plain_data_hands_out_no_members() {
    let map = mapped(&[(
        "rows.ts",
        "export const <<toRow ==toRow.>> = (<<items =~1>>) => ({\n  \
           <<name =name0:>>: \"a\",\n  \
           <<ids =ids0:>>: <<items ~1>>.map((item) => item.id),\n\
         });\n\
         export function <<told ==told().>>() {\n  \
           const inner = () => { return { <<draw =draw0:>>: () => 1 }; };\n  \
           return { <<total =total0:>>: inner() };\n\
         }\n\
         export function <<kept ==kept().>>(<<at =~2>>) {\n  \
           const <<answer =~3>> = { <<total =total1:>>: 1, <<stop =stop0:>>() {} };\n  \
           if (<<at ~2>>) { return <<answer ~3>>; }\n  \
           return null;\n\
         }",
    )]);
    let none = (vec![], vec![]);
    assert_eq!(members(&map, "rows.ts::toRow"), none);
    assert_eq!(members(&map, "rows.ts::told"), none);
    // A local that is returned is what it is.
    assert_eq!(
        members(&map, "rows.ts::kept"),
        (vec!["total"], vec!["stop"])
    );
}

#[test]
fn functions_that_answer_each_other_come_to_an_end() {
    let map = mapped(&[(
        "ring.ts",
        "export const <<one ==one.>> = () => ({ <<next =next0:>>: () => <<two two.>>() });\n\
         export const <<two ==two.>> = () => ({ ...<<one one.>>(), <<back =back0:>>: () => <<one one.>>() });\n\
         export const <<made =made.>> = { ...<<made made.>>, <<at =at0:>>: () => <<made made.>> };\n\
         export const <<self ==self.>> = () => <<self self.>>();",
    )]);
    assert_eq!(members(&map, "ring.ts::one").1, ["next", "next().back"]);
    assert_eq!(members(&map, "ring.ts::made").1, ["at", "at().at"]);
    assert_eq!(members(&map, "ring.ts::self"), (vec![], vec![]));
}

#[test]
fn a_line_that_only_passes_a_name_on_is_no_use_of_it() {
    let map = mapped(&[
        (
            "ui/card.ts",
            "const <<Card ==Card.>> = () => 1;\n\
             const <<Row ==Row.>> = () => 2;\n\
             export { <<Card Card.>>, <<Row Row.>> };\n\
             export default <<Card Card.>>;",
        ),
        (
            "ui/index.ts",
            "export * from <<\"./none\" ui/none.ts/>>;\n\
             export { <<Card ui/card.ts/Card.>> } from <<\"./card\" ui/card.ts/>>;",
        ),
        (
            "kit.ts",
            "export const <<first ==first.>> = () => 1;\n\
             import { <<Row ui/card.ts/Row.>> } from <<\"./ui/card\" ui/card.ts/>>;\n\
             export { <<Row ui/card.ts/Row.>> };",
        ),
        (
            "page.ts",
            "import { <<Card ui/card.ts/Card.>> } from <<\"./ui\" ui/index.ts/>>;\n\
             export function <<page ==page().>>() { <<Card ui/card.ts/Card.>>(); }",
        ),
    ]);
    let uses = |id: &str| users(&card(&map, id).function.uses);
    assert_eq!(uses("ui/card.ts::Card"), ["page of page.ts::page"]);
    assert_eq!(uses("ui/card.ts::Row"), [""; 0]);
    assert_eq!(map.levels["ui"].entered, ["shop/src/ui/card.ts::Card"]);
    assert_eq!(
        lines(&map, "ui"),
        [("page", "shop/src/ui/card.ts::Card", false)]
    );
    assert_eq!(lines(&map, "kit"), [("", "", false); 0]);
}

#[test]
fn what_a_box_passes_on_of_a_package_is_one_card() {
    let map = mapped(&[
        (
            "ui/button/index.ts",
            "\"use client\";\n\
             export type { <<ButtonProps ~1>> } from \"@kit/react\";\n\
             export { <<Button ~2>> } from \"@kit/react/button\";",
        ),
        (
            "ui/index.ts",
            "import { <<Tabs ~1>> as <<Tab ~2>> } from \"@kit/react\";\n\
             export { <<Button ~3>> } from <<\"./button\" ui/button/index.ts/>>;\n\
             export { <<Tab ~2>> };\n\
             export * from <<\"./own\" ui/own.ts/>>;",
        ),
        (
            "ui/own.ts",
            "export { <<memo ~1>> } from \"react\";\n\
             export const <<own ==own.>> = () => 1;",
        ),
        (
            "page.tsx",
            "import { <<Button ~7>>, <<Tab ~8>> as <<T ~8>>, <<own ui/own.ts/own.>> } from <<\"./ui\" ui/index.ts/>>;\n\
             import { <<Other ~9>> } from \"@kit/react\";\n\
             export const <<Page ==Page.>> = () => <<<Button ~7>>><<<T ~8>> /><<<Other ~9>> /></<<Button ~7>>>;",
        ),
    ]);
    // A package that a file passes on beside code of its own has none.
    let kit = "shop/src/ui/index.ts::@kit/react";
    assert_eq!(cards(&map, "ui"), [kit, "shop/src/ui/own.ts::own"]);
    let id = short(kit);
    assert_eq!(said(&map, id), "re-exports");
    assert_eq!(
        members(&map, id),
        (vec!["Tab", "Button", "ButtonProps"], vec![])
    );
    let [tab, button, props] = &card(&map, id).fields[..] else {
        panic!("{:?}", card(&map, id).fields);
    };
    assert_eq!((tab.line, tab.file.as_deref()), (3, None));
    let file = Some("src/ui/button/index.ts");
    assert_eq!((button.line, button.file.as_deref()), (3, file));
    assert_eq!(props.sig, "type ButtonProps");
    // Each is used where the project names it, by what it imports it as.
    let page = "Page of page.tsx::Page";
    assert_eq!(users(&button.uses), [page, page]);
    assert_eq!(users(&tab.uses), [page]);
    assert_eq!(map.levels["ui"].entered, [kit]);
    assert!(lines(&map, "ui").contains(&("page", kit, false)));
}

#[test]
fn a_name_bound_to_routes_alone_is_no_card() {
    let text = |more: &str| {
        format!(
            "import {{ <<Hono ~1>> }} from \"hono\";\n\
             export const <<books =books.>> = new <<Hono ~1>>()\n  \
               .get(\"/books\", (<<c =~2>>) => <<c ~2>>.json(<<list store.ts/list().>>())){more};\n\
             export default <<books books.>>;"
        )
    };
    let main = "import <<books books.ts/books.>> from <<\"./books\" books.ts/>>;\n\
                start(<<books books.ts/books.>>);";
    let alone = mapped(&[("books.ts", &text("")), ("main.ts", main), STORE]);
    assert_eq!(cards(&alone, "books"), ["shop/src/books.ts::GET /books"]);
    let route = &card(&alone, "books.ts::GET /books").function;
    assert_eq!(calls(route), ["store.ts::list"]);
    // With a function that is of no route, it is; the route is still its
    // own.
    let more = text("\n  .use(() => <<add store.ts/add().>>())");
    let with = mapped(&[("books.ts", &more), ("main.ts", main), STORE]);
    let books = &card(&with, "books.ts::books").function;
    assert_eq!(calls(books), ["books.ts::GET /books", "store.ts::add"]);
    assert_eq!(
        card(&with, "books.ts::GET /books").function.calls,
        route.calls
    );
}

#[test]
fn a_binding_changes_nothing_of_how_the_code_is_laid_out() {
    let files = [
        (
            "card.ts",
            "import { <<list store.ts/list().>> } from <<\"./store\" store.ts/>>;\n\
             <<list store.ts/list().>>();\n\
             export const <<Card =Card.>> = memo(() => <<list store.ts/list().>>());\n\
             export default memo(() => <<add store.ts/add().>>());",
        ),
        STORE,
    ];
    let (index, _) = shop(&files);
    let structure = Structure::of(&index);
    let paths: Vec<_> = structure.files.iter().map(|file| &file.module).collect();
    assert_eq!(
        paths,
        [
            &["shop", "src", "card", "ts"],
            &["shop", "src", "store", "ts"]
        ]
    );
    let [reference] = &structure.references[..] else {
        panic!("{:?}", structure.references);
    };
    // Before the first definition, a name is an import's.
    assert_eq!((reference.count, reference.line), (2, 3));
    assert_eq!(reference.within, "Card");
}

#[test]
fn the_order_of_the_files_makes_no_difference_to_what_is_bound() {
    let files = [
        (
            "a.ts",
            "export const <<a =a.>> = { <<of =of0:>>: <<b b.ts/b.>>, <<at =at0:>>: () => 1 };",
        ),
        ("b.ts", "export const <<b =b.>> = memo(<<c c.ts/c.>>);"),
        ("c.ts", "export const <<c =c.>> = { <<a a.ts/a. =a0:>> };"),
        STORE,
    ];
    let (mut index, boxes) = shop(&files);
    let map = generate(&index, &boxes, "");
    index.documents.reverse();
    assert_eq!(generate(&index, &boxes, ""), map);
}

#[test]
fn names_bound_to_parts_of_what_a_call_answers_are_cards_known_to_other_files() {
    let map = mapped(&[
        (
            "form.ts",
            "export const { <<useForm =~1>>, of: <<other =~2>> } = <<make ~3>>({ text: <<list store.ts/list().>> });\n\
             export const { <<limit =~4>> } = <<make ~3>>({ most: 3 });\n\
             function <<own ==own().>>() { <<useForm ~1>>(); }",
        ),
        (
            "kit/index.ts",
            "export { <<useForm ~1>> } from <<\"../form\" form.ts/>>;",
        ),
        (
            "page.ts",
            "import { <<useForm ~7>> } from <<\"./kit\" kit/index.ts/>>;\n\
             export function <<page ==page().>>() { <<useForm ~7>>(); }",
        ),
        STORE,
    ]);
    let [form, other, own] =
        ["useForm", "other", "own"].map(|name| format!("shop/src/form.ts::{name}"));
    let mut all = [form, other, own];
    all.sort();
    assert_eq!(cards(&map, "form"), all);
    assert_eq!(said(&map, "form.ts::useForm"), "binding");
    let form = &card(&map, "form.ts::useForm").function;
    assert_eq!(form.sig, "make({ text })");
    assert_eq!(
        users(&form.uses),
        ["own of form.ts::own", "page of page.ts::page"]
    );
    // The call's code is that of each.
    assert_eq!(calls(form), ["store.ts::list"]);
    let other = &card(&map, "form.ts::other").function;
    assert_eq!(calls(other), ["store.ts::list"]);
}

#[test]
fn a_name_bound_to_operations_a_function_answers_is_a_card_with_them() {
    let map = mapped(&[
        (
            "made.ts",
            "const <<makeApi ==makeApi.>> = (<<of =~1>>) => ({ <<all =all0:>>: () => <<list store.ts/list().>>() });\n\
             export const <<api =api.>> = <<makeApi makeApi.>>(1);\n\
             export const <<store =store.>> = (function () { return { <<get =get0:>>: () => 1, <<most =most0:>>: 3 }; })();\n\
             export const <<limits =limits.>> = (() => ({ <<least =least0:>>: 1 }))();",
        ),
        (
            "page.ts",
            "export function <<page ==page().>>() { <<api made.ts/api.>>.<<all made.ts/all0:>>(); <<store made.ts/store.>>.<<get made.ts/get0:>>(); }",
        ),
        STORE,
    ]);
    assert_eq!(
        cards(&map, "made"),
        [
            "shop/src/made.ts::api",
            "shop/src/made.ts::makeApi",
            "shop/src/made.ts::store"
        ]
    );
    assert_eq!(members(&map, "made.ts::api").1, ["all"]);
    assert_eq!(members(&map, "made.ts::store"), (vec!["most"], vec!["get"]));
    let page = ["page of page.ts::page"];
    assert_eq!(users(&card(&map, "made.ts::api").functions[0].uses), page);
    assert_eq!(users(&card(&map, "made.ts::store").functions[0].uses), page);
}

#[test]
fn a_function_beside_a_binding_on_its_line_keeps_its_card() {
    let map = mapped(&[(
        "small.ts",
        "export const <<kept =kept.>> = memo(() => 1);export function <<beside ==beside().>>() {}",
    )]);
    assert_eq!(
        cards(&map, "small"),
        ["shop/src/small.ts::beside", "shop/src/small.ts::kept"]
    );
}

#[test]
fn what_many_functions_answer_of_each_other_is_looked_at_so_far() {
    // Each of them answers what any other does, so that the ways through
    // them are more than could be gone.
    let names: Vec<String> = (0..16).map(|at| format!("parse{at}")).collect();
    let answer = |name: &String| format!("if (x) return <<{name} {name}().>>(x);\n");
    let all: String = names.iter().map(answer).collect();
    let function = |name: &String| format!("function <<{name} =={name}().>>(x) {{\n{all}}}\n");
    let text: String = names.iter().map(function).collect();
    assert_eq!(cards(&mapped(&[("parse.ts", &text)]), "parse").len(), 16);
}

#[test]
fn barrels_that_pass_on_all_of_each_other_come_to_an_end() {
    let paths: Vec<String> = (0..12).map(|at| format!("b{at}/index.ts")).collect();
    let passed = |path: &String| format!("export * from <<\"../{path}\" {path}/>>;\n");
    let mut text: String = paths.iter().map(passed).collect();
    text.push_str("export { <<Kit ~1>> } from \"kit\";");
    let mut files: Vec<(&str, &str)> = paths.iter().map(|path| (path.as_str(), &*text)).collect();
    files.push((
        "page.ts",
        "import { <<none ~1>>, <<Kit ~2>> } from <<\"./b1\" b1/index.ts/>>;\n\
         export function <<page ==page().>>() { <<none ~1>>(); <<Kit ~2>>(); }",
    ));
    let map = mapped(&files);
    let kit = &card(&map, "b1/index.ts::kit").fields[0];
    assert_eq!(users(&kit.uses), ["page of page.ts::page"]);
}

#[test]
fn an_alias_or_an_address_is_no_package() {
    let map = mapped(&[(
        "ui/index.ts",
        "export { <<a ~1>> } from \"$lib/a\";\n\
         export { <<b ~2>> } from \"https://kit.dev/b.js\";\n\
         export { <<c ~3>> } from \"node:path\";",
    )]);
    let of: Vec<&str> = map.functions.keys().map(String::as_str).collect();
    assert_eq!(of, ["shop/src/ui/index.ts::node:path"]);
}
