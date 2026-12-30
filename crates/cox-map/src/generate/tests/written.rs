//! Where the code of each function is, and where the names in it lead.

use super::functions::{shop, shop_boxes};
use super::routes::{SETUP, setup, setup_to, unresolved};
use super::*;
use super::{bindings, routes};
use crate::generated::Written;

/// The code of the function `key` of `map`.
fn code<'m>(map: &'m Generated, key: &str) -> &'m Written {
    let function = map.function(key).unwrap_or_else(|| panic!("no {key}"));
    let code = function.code.as_ref();
    code.unwrap_or_else(|| panic!("no code of {key}"))
}

/// A name: its line, its columns, and where it leads.
type Told<'m> = (u32, (u32, u32), &'m str);

/// The lines of `written`, and each name in it.
fn told(written: &Written) -> ((u32, u32), Vec<Told<'_>>) {
    let names = written.names.iter();
    let names = names.map(|name| (name.line, (name.from, name.to), &*name.key));
    ((written.from, written.to), names.collect())
}

#[test]
fn the_code_of_a_function_has_its_lines_and_where_its_names_lead() {
    let map = generated(&shop_boxes(), &shop());
    let (lines, names) = told(code(&map, "app/api::list"));
    // Its documentation is of it.
    assert_eq!(lines, (1, 7));
    let (items, reply) = ("app/cart/Cart::items", "app/api::reply");
    assert_eq!(
        names,
        [
            (3, (16, 21), reply),
            (4, (9, 14), items),
            (5, (4, 9), reply),
            (6, (4, 9), reply)
        ]
    );
    let (lines, names) = told(code(&map, "app/cart/Cart::items"));
    assert_eq!(lines, (5, 5));
    assert_eq!(names, [(5, (26, 31), "app/cart::price")]);
    // A type is named by its card.
    let (_, names) = told(code(&map, "app/cart::empty"));
    assert_eq!(names, [(8, (24, 28), "app/cart/Cart"), (9, (9, 14), items)]);
    assert_eq!(map.function("app/cart/Cart"), None);
    assert_eq!(map.function("app/cart/Cart.open"), None);
    assert_eq!(map.function("app/cart::none"), None);
}

#[test]
fn the_names_of_a_line_count_their_columns_as_a_page_does() {
    let mut file = File::new(
        "src/lib.rs",
        "fn draw() { say(\"\u{1f600}\u{3042}\"); draw(); say(\"\"); }\nfn say() {}",
    );
    file.define(&rust("draw()."), kind::FUNCTION, 0, "draw", (0, 0));
    file.define(&rust("say()."), kind::FUNCTION, 1, "say", (1, 1));
    let last = file.lines[0].rfind("say").unwrap();
    let last = i32::try_from(last).unwrap();
    file.refer(&rust("say()."), 0, "say");
    file.refer(&rust("draw()."), 0, "draw");
    file.refer(&rust("say()."), 0, "say");
    file.occurrences.last_mut().unwrap().range = vec![0, last, last + 3];
    let boxes = one_level("app", [0, 0, 400, 300], &[("all", &["src"], [0, 0])]);
    let mut index = index(&[file]);
    let map = generated(&boxes, &index);
    // One that calls itself does not lead to itself.
    let (_, names) = told(code(&map, "app::draw"));
    assert_eq!(
        names,
        [(1, (12, 15), "app::say"), (1, (32, 35), "app::say")]
    );
    // Without the text there is no telling the columns, but the lines are
    // the same.
    index.documents[0].text.clear();
    let map = generated(&boxes, &index);
    assert_eq!(told(code(&map, "app::draw")), ((1, 1), Vec::new()));
}

#[test]
fn the_code_of_a_route_is_its_own_not_that_of_what_registers_it() {
    let names = setup().into_iter().chain([unresolved()]).collect();
    let map = routes::mapped(SETUP, names);
    let of = |name: &str| told(code(&map, &format!("shop/src/main.ts::{name}")));
    let (list, add) = ("shop/src/store.ts::list", "shop/src/store.ts::add");
    let (get, post) = (
        "shop/src/main.ts::GET /brands",
        "shop/src/main.ts::POST /brands",
    );
    assert_eq!(of("GET /brands"), ((4, 6), vec![(5, (11, 15), list)]));
    assert_eq!(
        of("POST /brands"),
        ((7, 7), vec![(7, (42, 45), add), (7, (46, 50), list)])
    );
    let (lines, names) = of("setup");
    assert_eq!(lines, (3, 9));
    let keys: Vec<&str> = names.iter().map(|(_, _, key)| *key).collect();
    let allowed = "shop/src/store.ts::allowed";
    assert_eq!(keys, [get, list, post, add, list, allowed]);
}

#[test]
fn routes_on_one_line_have_each_their_own_names() {
    let text = "\
import type { Hono } from \"hono\";
import { list, add } from \"./store\";
export function setup(app: Hono, deps: Deps) {
  app.get(\"/a\", () => list()).post(\"/b\", () => add());
}";
    let names = setup_to(4).into_iter().chain([unresolved()]);
    let map = routes::mapped(text, names.collect());
    let of = |name: &str| {
        let (lines, names) = told(code(&map, &format!("shop/src/main.ts::{name}")));
        let keys: Vec<&str> = names.into_iter().map(|(_, _, key)| key).collect();
        (lines, keys)
    };
    assert_eq!(of("GET /a"), ((4, 4), vec!["shop/src/store.ts::list"]));
    assert_eq!(of("POST /b"), ((4, 4), vec!["shop/src/store.ts::add"]));
}

#[test]
fn the_code_of_a_binding_starts_at_its_name() {
    let map = bindings::mapped(&[
        (
            "card.tsx",
            "import { memo } from \"react\";\n\
             const <<Pair =Pair.>> = memo(() => <<list store.ts/list().>>()), \
             <<Card =Card.>> = memo(() => {\n  \
               <<add store.ts/add().>>();\n\
             });",
        ),
        ("kit.ts", "export { <<Kit ~1>> } from \"kit\";"),
        (
            "store.ts",
            "export function <<list ==list().>>() {}\n\
             export function <<add ==add().>>() {}",
        ),
    ]);
    let of = |name: &str| told(code(&map, &format!("shop/src/card.tsx::{name}")));
    let (list, add) = ("shop/src/store.ts::list", "shop/src/store.ts::add");
    assert_eq!(of("Pair"), ((2, 2), vec![(2, (24, 28), list)]));
    assert_eq!(of("Card"), ((2, 4), vec![(3, (2, 5), add)]));
    // What a package has is written there, not here.
    assert_eq!(bindings::card(&map, "kit.ts::kit").function.code, None);
}

#[test]
fn the_code_of_a_member_is_where_the_record_has_it() {
    let map = bindings::handed_on();
    let all = code(&map, "shop/src/shop.ts::useShop::detail.useAll");
    let list = "shop/src/store.ts::list";
    let (lines, names) = told(all);
    assert_eq!(lines, (3, 3));
    let keys: Vec<&str> = names.iter().map(|(_, _, key)| *key).collect();
    assert_eq!(keys, [list]);
    // Of all that lead to one card, the key is one text.
    let model = code(&map, "shop/src/model.ts::model");
    let same = model.names.iter().find(|name| &*name.key == list).unwrap();
    assert!(std::sync::Arc::ptr_eq(&same.key, &all.names[0].key));
}

#[test]
fn a_field_named_where_it_is_written_is_told_apart_from_one_that_is_read() {
    let mut file = File::new(
        "src/lib.rs",
        "struct Cart { count: usize }\nfn add(cart: &mut Cart) { cart.count += cart.count; }",
    );
    file.define(&rust("Cart#"), kind::STRUCT, 0, "Cart", (0, 0));
    file.define(&rust("Cart#count."), kind::FIELD, 0, "count", (0, 0));
    file.define(&rust("add()."), kind::FUNCTION, 1, "add", (1, 1));
    file.refer(&rust("Cart#count."), 1, "count");
    let last = i32::try_from(file.lines[1].rfind("count").unwrap()).unwrap();
    file.refer(&rust("Cart#count."), 1, "count");
    file.occurrences.last_mut().unwrap().range = vec![1, last, last + 5];
    let boxes = one_level("app", [0, 0, 400, 300], &[("all", &["src"], [0, 0])]);
    let map = generated(&boxes, &index(&[file]));
    let names = code(&map, "app::add").names.iter();
    let writes: Vec<_> = names.map(|name| (&*name.key, name.writes)).collect();
    assert_eq!(
        writes,
        [("app/Cart.count", true), ("app/Cart.count", false)]
    );
}
