//! Where the code of each function and each type is, and where the names in
//! it lead.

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

/// The excerpts of the code of the type `id` of `map`: the file and the lines
/// of each.
fn excerpts<'m>(map: &'m Generated, id: &str) -> Vec<(&'m str, (u32, u32))> {
    let code = map.types[id].code.iter();
    code.map(|excerpt| (&*excerpt.file, told(&excerpt.written).0))
        .collect()
}

/// Boxes with one that owns all of `src`.
fn all() -> Boxes {
    one_level("app", [0, 0, 400, 300], &[("all", &["src"], [0, 0])])
}

/// A cart, and what is of it apart from it, past an item and a function.
fn cart() -> File {
    let mut file = File::new(
        "src/lib.rs",
        "\
/// Holds the items.
#[derive(Debug)]
pub struct Cart {
    items: Vec<Item>,
}

/// One of them.
pub struct Item {
    price: u32,
}

/// All that a cart does.
impl Cart {
    const MOST: usize = 9;

    /// Puts one in.
    pub fn add(&mut self, item: Item) {
        self.items.push(item);
    }
}

fn price(item: &Item) -> u32 {
    let one = item.price;
    one
}
/// As it is sold.
#[expect(clippy::all)]
impl<T> Show<T> for Cart
where
    T: Into<Item>,
{
    fn show(&self) -> u32 {
        price(&self.items[0])
    }
}
static ONE: u32 = 1;",
    );
    file.define(&rust("Cart#"), kind::STRUCT, 2, "Cart", (0, 4));
    file.define(&rust("Cart#items."), kind::FIELD, 3, "items", (3, 3));
    file.refer(&rust("Item#"), 3, "Item");
    file.define(&rust("Item#"), kind::STRUCT, 7, "Item", (6, 9));
    file.define(&rust("Item#price."), kind::FIELD, 8, "price", (8, 8));
    file.refer(&rust("Cart#"), 12, "Cart");
    let add = rust("impl#[Cart]add().");
    file.define(&add, kind::METHOD, 16, "add", (15, 18));
    file.refer(&rust("Item#"), 16, "Item");
    file.refer(&rust("Cart#items."), 17, "items");
    file.define(&rust("price()."), kind::FUNCTION, 21, "price", (21, 24));
    file.refer(&rust("Cart#"), 27, "Cart");
    let show = rust("impl#[Cart][`Show<T>`]show().");
    file.define(&show, kind::METHOD, 31, "show", (31, 33));
    file.refer(&rust("price()."), 32, "price");
    file
}

#[test]
fn the_code_of_a_type_is_its_definition_and_its_functions_with_what_each_is_under() {
    let mut index = index(&[cart()]);
    let map = generated(&all(), &index);
    let code = map.types["app/Cart"].code.iter();
    let code: Vec<_> = code.map(|excerpt| told(&excerpt.written)).collect();
    let (item, items) = ("app/Item", "app/Cart.items");
    // None of the names is the cart's own.
    assert_eq!(
        code,
        [
            ((1, 5), vec![(4, (15, 19), item)]),
            ((12, 20), vec![(17, (32, 36), item), (18, (13, 18), items)]),
            ((26, 35), vec![(33, (8, 13), "app::price")]),
        ]
    );
    // The code of a function stays its own lines.
    assert_eq!(
        told(super::written::code(&map, "app/Cart::add")).0,
        (16, 19)
    );
    assert_eq!(excerpts(&map, "app/Item"), [("src/lib.rs", (7, 10))]);

    // Without the text there is no telling what a function is under.
    index.documents[0].text.clear();
    let map = generated(&all(), &index);
    let lines = [(1, 5), (16, 19), (32, 34)].map(|lines| ("src/lib.rs", lines));
    assert_eq!(excerpts(&map, "app/Cart"), lines);
}

#[test]
fn the_excerpt_a_type_is_defined_in_is_first_then_those_of_its_file() {
    let method = |name: &str| format!("impl Cart {{\n    fn {name}(&self) {{}}\n}}\n");
    let far = "\n".repeat(5);
    let define = |file: &mut File, line: usize, name: &str| {
        let symbol = rust(&format!("cart/impl#[Cart]{name}()."));
        file.define(&symbol, kind::METHOD, line, name, (line, line));
    };
    let text = format!(
        "{}{far}struct Cart;\n{far}{}",
        method("early"),
        method("late")
    );
    let mut cart = File::new("src/cart.rs", &text);
    cart.define(&rust("cart/Cart#"), kind::STRUCT, 8, "Cart", (8, 8));
    define(&mut cart, 1, "early");
    define(&mut cart, 15, "late");
    let [mut before, mut after] =
        ["src/a.rs", "src/z.rs"].map(|path| File::new(path, &method("other")));
    define(&mut before, 1, "other");
    define(&mut after, 1, "other");
    after.occurrences[0].symbol = rust("cart/impl#[Cart]another().");
    after.symbols[0].symbol = rust("cart/impl#[Cart]another().");
    let map = generated(&all(), &index(&[after, cart, before]));
    assert_eq!(
        excerpts(&map, "app/cart/Cart"),
        [
            ("src/cart.rs", (9, 9)),
            ("src/cart.rs", (1, 3)),
            ("src/cart.rs", (15, 17)),
            ("src/a.rs", (1, 3)),
            ("src/z.rs", (1, 3)),
        ]
    );
}

/// A symbol of the module `shop.py` of a Python package.
fn python(path: &str) -> String {
    format!("scip-python python shop 0.1.0 `shop`/{path}")
}

#[test]
fn a_class_that_holds_its_functions_is_one_excerpt() {
    let text = "\
import till

@till.counted
class Shop:
    def open(self):
        self.till = till.new()

    def close(self):
        del self.till
SHOP = Shop()
SHOP.open()";
    let mapped = |class: (usize, usize)| {
        let mut file = File::new("src/shop.py", text);
        file.define(&python("Shop#"), kind::CLASS, 3, "Shop", class);
        file.define(&python("Shop#open()."), kind::METHOD, 4, "open", (4, 5));
        file.define(&python("Shop#close()."), kind::METHOD, 7, "close", (7, 8));
        generated(&all(), &index(&[file]))
    };
    let whole = [("src/shop.py", (4, 9))];
    assert_eq!(excerpts(&mapped((3, 8)), "shop/Shop"), whole);
    // Of an index that has of a class its first line alone, what follows it
    // is no more of it, and what is right before it is.
    let whole = [("src/shop.py", (3, 9))];
    assert_eq!(excerpts(&mapped((3, 3)), "shop/Shop"), whole);
}

#[test]
fn a_type_defined_in_several_places_has_an_excerpt_of_each_but_in_tests() {
    let part = |path: &str, field: &str| {
        let text = format!("partial class Shop {{\n  int {field};\n}}");
        let mut file = File::new(path, &text);
        file.define(&rust("Shop#"), kind::CLASS, 0, "Shop", (0, 2));
        file
    };
    let map = generated(
        &all(),
        &index(&[
            part("src/b.cs", "b"),
            part("src/a.cs", "a"),
            part("src/tests/a.cs", "t"),
        ]),
    );
    let both = [("src/a.cs", (1, 3)), ("src/b.cs", (1, 3))];
    assert_eq!(excerpts(&map, "app/Shop"), both);
}

#[test]
fn the_functions_of_a_type_that_are_tests_are_not_of_its_code() {
    let mut file = cart();
    let full = file.lines.len() + 7;
    let tests =
        "\n\n\n\n#[cfg(test)]\nmod tests {\n    impl Cart {\n        fn full() {}\n    }\n}";
    file.lines.extend(tests.split('\n').map(str::to_owned));
    let symbol = rust("tests/impl#[Cart]full().");
    file.define(&symbol, kind::METHOD, full, "full", (full, full));
    let map = generated(&all(), &index(&[file]));
    let lines = [(1, 5), (12, 20), (26, 35)].map(|lines| ("src/lib.rs", lines));
    assert_eq!(excerpts(&map, "app/Cart"), lines);
}
