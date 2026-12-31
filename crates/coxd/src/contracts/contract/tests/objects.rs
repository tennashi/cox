//! What the page is told of a contract's Quint model by its objects: the
//! types, the operations on each object clause by clause, what each
//! property reads, and what the contract adds to them.

use super::*;

const SPEC: &str = r#"// A kitchen that takes orders for tables.
module kitchen {
  const CHECKED: bool
  const LOOSE: bool
  const TABLES: Set[str]

  type Stage = Taken | Served | Dropped
  // One dish of an order
  type Dish = { name: str, done: bool }
  type Order = { id: int, table: str, stage: Stage, dishes: List[Dish] }
  type Bill = { order: int, sum: int }

  var orders: int -> Order
  var bills: Set[Bill]
  var day: int

  // Whether it is still cooked
  pure def isOpen(o: Order): bool = o.stage == Taken
  def open: Set[Order] = orders.keys().map(k => orders.get(k)).filter(o => isOpen(o))
  pure def count(o: Order): int = o.dishes.foldl(0, (sum, d) => if (d.done) sum + 1 else sum)
  pure def free(t: str, those: Set[Order]): bool = and {
    CHECKED implies those.forall(o => o.table != t),
    LOOSE implies t != "",
  }

  action init = all { orders' = Map(), bills' = Set(), day' = 0 }

  // A waiter takes an order
  action take = {
    nondet t = TABLES.oneOf()
    val id = orders.keys().size() + 1
    all {
      CHECKED implies free(t, open),
      orders' = orders.put(id, { id: id, table: t, stage: Taken, dishes: List() }),
      bills' = bills, day' = day,
    }
  }
  action sets(id: int, o: Order): bool = all {
    orders' = orders.set(id, o), bills' = bills, day' = day,
  }
  action serve(late: bool): bool = {
    nondet id = orders.keys().oneOf()
    val o = orders.get(id)
    all { isOpen(o), sets(id, { ...o, stage: Served }) }
  }
  action serveSoon = serve(false)
  action serveLate = all { day > 0, serve(true) }
  action add = {
    nondet id = orders.keys().oneOf()
    val o = orders.get(id)
    all {
      isOpen(o),
      orders' = orders.set(id, { ...o, dishes: o.dishes.append({ name: "soup", done: false }) }),
      bills' = bills, day' = day,
    }
  }
  action settle = {
    nondet id = orders.keys().oneOf()
    val o = orders.get(id)
    val n = count(o)
    all {
      day' = day,
      if (isOpen(o)) {
        all { orders' = orders.set(id, { ...o, stage: Dropped }), bills' = bills }
      } else {
        all { bills' = bills.union(Set({ order: id, sum: n })), orders' = orders }
      },
    }
  }
  action night = all { day' = day + 1, orders' = orders, bills' = bills }
  action step = any { take, serveSoon, serveLate, add, settle, night }

  val oneOpenPerTable = TABLES.forall(t => open.filter(o => o.table == t).size() <= 1)
  val billed = bills.forall(b => b.sum >= 0)
}
module tonight { import kitchen(CHECKED = true, LOOSE = false, TABLES = Set("a", "b")).* }
"#;

const CODE: &str = "\
export function take(table: string) {
  if (open(table)) {
    throw new Error(\"taken\");
  }
  return insert(table);
}
export function importOrders(rows: Row[]) {
  rows.forEach(insert);
}
const insert = (table) => db.orders.add(table);
";

/// A contract with nothing of the objects in it.
fn plain() -> Value {
    json!({
        "title": "Kitchen",
        "invariants": [
            { "id": "one-open", "says": "One open order for a table" },
            { "id": "billed", "says": "No bill below nothing" },
        ],
        "model": {
            "file": "kitchen.qnt",
            "main": "tonight",
            "properties": { "one-open": "oneOpenPerTable", "billed": "billed" },
            "pairs": [
                { "id": "orders", "symbols": ["orders"], "says": "The orders of tonight" },
                { "id": "take", "symbols": ["take"],
                  "links": [{ "says": "The table is free", "quint": ["free(t, open)"],
                              "code": [{ "code": "src/kitchen.ts", "has": "if (open(table)) {" }] }] },
            ],
        },
    })
}

/// The same with what a contract may say of the objects.
fn said() -> Value {
    let mut contract = plain();
    let model = &mut contract["model"];
    let take = &mut model["pairs"][1];
    take["role"] = json!("Seat");
    take["object"] = json!("Order");
    let link = &mut take["links"][0];
    link["role"] = json!("precondition");
    link["gap_id"] = json!("G1");
    link["store"] = json!("db");
    link["code"][0]["until"] = json!("}");
    model["stores"] = json!([{ "id": "db", "says": "The table of orders",
        "code": [{ "code": "src/kitchen.ts", "has": "db.orders.add(table)" }] }]);
    model["outside"] = json!([{ "id": "import", "object": "Order", "kind": "outside",
        "says": "Orders are imported", "role": "Import", "like": "take", "note": "No check",
        "gap_id": "G2", "code": [{ "code": "src/kitchen.ts", "has": "rows.forEach(insert);" }] }]);
    model["unverified"] =
        json!([{ "property": "one-open", "says": "Two at once", "gap_id": "G1" }]);
    model["contrasts"] = json!([{ "property": "one-open", "object": "Order",
        "guard": { "in": "free", "has": "o.table != t", "says": "Every order" },
        "read": { "in": "oneOpenPerTable", "has": "o.table == t", "says": "The open ones" },
        "same": false, "says": "They differ", "gap_id": "G3" }]);
    contract
}

fn built(contract: &Value, spec: &str) -> Project {
    Project::with(&[
        ("contracts/kitchen/contract.json", &contract.to_string()),
        ("contracts/kitchen/kitchen.qnt", spec),
        ("src/kitchen.ts", CODE),
    ])
}

fn model_of(project: &Project) -> Value {
    let model = project.drawn("kitchen").model;
    serde_json::to_value(model.expect("the contract has a model")).unwrap()
}

fn told(contract: &Value) -> Value {
    model_of(&built(contract, SPEC))
}

/// The one of `list` whose `key` is `name`.
fn of<'m>(list: &'m Value, key: &str, name: &str) -> &'m Value {
    let mut all = list.as_array().unwrap().iter();
    all.find(|one| one[key] == name)
        .unwrap_or_else(|| panic!("no {name} in {list}"))
}

fn text(pieces: &Value) -> String {
    let pieces = pieces.as_array().unwrap().iter();
    pieces.map(|one| one["text"].as_str().unwrap()).collect()
}

/// Each clause of `action` by its kind, its text and the branch it is in.
fn clauses(action: &Value) -> Vec<(&str, String, &str)> {
    let clauses = action["clauses"].as_array().unwrap().iter();
    clauses
        .map(|one| {
            let when = one["when"].as_str().unwrap_or_default();
            (one["kind"].as_str().unwrap(), text(&one["expr"]), when)
        })
        .collect()
}

/// The pieces of `pieces` that say `name`, each by its kind and its type.
fn named<'m>(pieces: &'m Value, name: &str) -> Vec<(&'m str, &'m str)> {
    let pieces = pieces.as_array().unwrap().iter();
    pieces
        .filter(|one| one["text"] == name)
        .map(|one| {
            (
                one["kind"].as_str().unwrap_or_default(),
                one["is"].as_str().unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
fn each_type_is_told_with_its_fields_or_its_variants() {
    let model = told(&plain());
    assert_eq!(model["problems"], json!([]));
    let stage = of(&model["types"], "name", "Stage");
    assert_eq!(
        (&stage["kind"], &stage["variants"]),
        (&json!("enum"), &json!(["Taken", "Served", "Dropped"]))
    );
    let dish = of(&model["types"], "name", "Dish");
    assert_eq!(
        (&dish["kind"], &dish["says"], &dish["from"]),
        (&json!("record"), &json!("One dish of an order"), &json!(9))
    );
    let order = of(&model["types"], "name", "Order");
    assert_eq!(
        order["fields"],
        json!([
            { "name": "id", "is": "int", "names": [] },
            { "name": "table", "is": "str", "names": [] },
            { "name": "stage", "is": "Stage", "names": ["Stage"] },
            { "name": "dishes", "is": "List[Dish]", "names": ["Dish"] },
        ])
    );
}

#[test]
fn a_bound_name_is_told_with_its_type_and_a_field_with_the_type_that_has_it() {
    let model = told(&plain());
    let body = |name: &str| &of(&model["defs"], "name", name)["body"];
    // What a method is called on says what its operator is given.
    let property = &model["properties"][0]["expr"];
    assert_eq!(named(property, "t"), [("var", "str"); 2]);
    assert_eq!(named(property, "o"), [("var", "Order"); 2]);
    assert_eq!(named(body("open"), "k"), [("var", "int"); 2]);
    assert_eq!(named(body("count"), "sum"), [("var", "int"); 3]);
    assert_eq!(named(body("count"), "d"), [("var", "Dish"); 2]);
    // What a definition is given is of the type it says.
    assert_eq!(named(body("isOpen"), "o"), [("var", "Order")]);
    let field = (property.as_array().unwrap().iter())
        .find(|one| one["text"] == "table")
        .unwrap();
    assert_eq!(
        field,
        &json!({ "text": "table", "kind": "field", "field": "Order.table", "is": "str",
                 "of": "Order" })
    );
    // What a body binds is of what it is given.
    let settle = of(&model["actions"], "name", "settle");
    let bill = &settle["clauses"][1]["expr"];
    assert_eq!(named(bill, "n"), [("var", "int")]);
    assert_eq!(named(bill, "id"), [("var", "int")]);
    let take = of(&model["actions"], "name", "take");
    assert_eq!(named(&take["clauses"][0]["expr"], "t"), [("var", "str")]);
    // A name of the specification is told by its kind.
    assert_eq!(named(property, "open"), [("def", "Set[Order]")]);
    assert_eq!(named(property, "TABLES"), [("const", "Set[str]")]);
    assert_eq!(named(body("isOpen"), "Taken"), [("variant", "Stage")]);
}

#[test]
fn an_action_is_told_by_what_it_asks_for_and_what_it_changes() {
    let model = told(&plain());
    let names: Vec<&str> = (model["actions"].as_array().unwrap().iter())
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["take", "serve", "add", "settle", "night"]);
    let take = of(&model["actions"], "name", "take");
    assert_eq!(
        (&take["says"], &take["from"], &take["to"], &take["pair"]),
        (
            &json!("A waiter takes an order"),
            &json!(29),
            &json!(37),
            &json!("take")
        )
    );
    // What stays as it is is no clause.
    assert_eq!(
        clauses(take),
        [
            ("pre", "CHECKED implies free(t, open)".to_owned(), ""),
            (
                "post",
                "orders' = orders.put(id, { id: id, table: t, stage: Taken, dishes: List() })"
                    .to_owned(),
                ""
            ),
        ]
    );
    let made = &take["clauses"][1];
    assert_eq!(
        (
            &made["vars"],
            &made["creates"],
            &made["objects"],
            &made["line"]
        ),
        (
            &json!(["orders"]),
            &json!(["Order"]),
            &json!(["Order"]),
            &json!(34)
        )
    );
}

#[test]
fn what_an_action_it_calls_changes_counts_for_an_action_and_one_that_only_calls_is_an_entry() {
    let model = told(&plain());
    let serve = of(&model["actions"], "name", "serve");
    assert_eq!(
        clauses(serve),
        [
            ("pre", "isOpen(o)".to_owned(), ""),
            ("post", "sets(id, { ...o, stage: Served })".to_owned(), ""),
        ]
    );
    let sets = &serve["clauses"][1];
    assert_eq!(
        (
            &sets["calls"],
            &sets["vars"],
            &sets["writes"],
            &sets["objects"]
        ),
        (
            &json!("sets"),
            &json!(["orders"]),
            &json!(["Order.stage"]),
            &json!(["Order"])
        )
    );
    let entries = serve["entries"].as_array().unwrap();
    assert_eq!(
        (
            &entries[0]["name"],
            text(&entries[0]["call"]),
            &entries[0]["clauses"]
        ),
        (&json!("serveSoon"), "serve(false)".to_owned(), &json!([]))
    );
    assert_eq!(entries[1]["name"], "serveLate");
    assert_eq!(clauses(&entries[1]), [("pre", "day > 0".to_owned(), "")]);
}

#[test]
fn the_clauses_of_a_branch_are_told_with_its_condition() {
    let model = told(&plain());
    let settle = of(&model["actions"], "name", "settle");
    assert_eq!(
        clauses(settle),
        [
            (
                "post",
                "orders' = orders.set(id, { ...o, stage: Dropped })".to_owned(),
                "isOpen(o)"
            ),
            (
                "post",
                "bills' = bills.union(Set({ order: id, sum: n }))".to_owned(),
                "else"
            ),
        ]
    );
    let [dropped, billed] = [0, 1].map(|nth| &settle["clauses"][nth]);
    assert_eq!(
        (&dropped["writes"], &billed["creates"]),
        (&json!(["Order.stage"]), &json!(["Bill"]))
    );
}

#[test]
fn a_switch_that_is_on_is_left_out_of_what_is_shown() {
    let model = told(&plain());
    let take = of(&model["actions"], "name", "take");
    let asked = &take["clauses"][0];
    assert_eq!(
        (text(&asked["shown"]), &asked["switch"]),
        ("free(t, open)".to_owned(), &json!("CHECKED"))
    );
    assert_eq!(take["clauses"][1].get("shown"), None);
    // One that is off stays, with what it switches.
    let free = of(&model["defs"], "name", "free");
    assert_eq!(
        text(&free["shown"]),
        "and { those.forall(o => o.table != t), LOOSE implies t != \"\", }"
    );

    let off = SPEC.replace("CHECKED = true", "CHECKED = false");
    let model = model_of(&built(&plain(), &off));
    let take = of(&model["actions"], "name", "take");
    assert_eq!(take["clauses"][0].get("shown"), None);
    assert_eq!(of(&model["defs"], "name", "free").get("shown"), None);
}

#[test]
fn an_object_is_told_with_the_operations_on_it_and_what_holds_it() {
    let model = told(&plain());
    let objects: Vec<(&str, &str)> = (model["objects"].as_array().unwrap().iter())
        .map(|one| (one["name"].as_str().unwrap(), one["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        objects,
        [
            ("Dish", "type"),
            ("Order", "type"),
            ("Bill", "type"),
            ("day", "state")
        ]
    );
    let order = of(&model["objects"], "name", "Order");
    assert_eq!(
        order["held"],
        json!([{ "name": "orders", "is": "int -> Order" }])
    );
    assert_eq!(
        order["operations"],
        json!([
            { "action": "take", "role": "create", "primary": true, "writes": [] },
            { "action": "serve", "role": "update", "primary": true, "writes": ["Order.stage"] },
            { "action": "settle", "role": "update", "primary": true, "writes": ["Order.stage"] },
        ])
    );
    assert_eq!(
        order["references"],
        json!([
            "orders",
            "isOpen",
            "open",
            "count",
            "free",
            "oneOpenPerTable"
        ])
    );
    // A record put into a field of another is of its own type.
    let dish = of(&model["objects"], "name", "Dish");
    assert_eq!(
        (&dish["held"], &dish["operations"], &dish["says"]),
        (
            &json!([{ "name": "Order.dishes", "is": "List[Dish]" }]),
            &json!([{ "action": "add", "role": "create", "primary": true, "writes": [] }]),
            &json!("One dish of an order")
        )
    );
    let bill = of(&model["objects"], "name", "Bill");
    assert_eq!(
        bill["operations"],
        json!([{ "action": "settle", "role": "create", "primary": false, "writes": [] }])
    );
    // A variable of no records is an object where it is changed alone.
    let day = of(&model["objects"], "name", "day");
    assert_eq!(
        (&day["held"], &day["operations"]),
        (
            &json!([{ "name": "day", "is": "int" }]),
            &json!([{ "action": "night", "role": "update", "primary": true, "writes": [] }])
        )
    );
}

#[test]
fn a_property_is_told_with_what_it_reads_and_the_operations_it_stands_against() {
    let model = told(&plain());
    let one_open = &model["properties"][0];
    assert_eq!(one_open["reads"], json!(["Order.table", "Order.stage"]));
    assert_eq!(one_open["objects"], json!(["Order"]));
    assert_eq!(one_open["defs"], json!(["TABLES", "open"]));
    assert_eq!(one_open["operations"], json!(["take", "serve", "settle"]));
    let billed = &model["properties"][1];
    assert_eq!(
        (&billed["reads"], &billed["objects"], &billed["operations"]),
        (&json!(["Bill.sum"]), &json!(["Bill"]), &json!(["settle"]))
    );
    let open = of(&model["defs"], "name", "open");
    assert_eq!(
        (
            &open["kind"],
            &open["head"],
            &open["reads"],
            &open["objects"]
        ),
        (
            &json!("def"),
            &json!("open: Set[Order]"),
            &json!(["Order.stage"]),
            &json!(["Order"])
        )
    );
}

#[test]
fn a_contract_that_says_nothing_of_the_objects_is_told_with_those_of_its_specification() {
    let model = told(&plain());
    assert_eq!(model["problems"], json!([]));
    for list in ["stores", "outside", "unverified", "contrasts"] {
        assert_eq!(model[list], json!([]), "{list}");
    }
    let take = &model["pairs"][1];
    assert_eq!((take.get("role"), take.get("object")), (None, None));
    let link = &take["links"][0];
    assert_eq!(
        (link.get("role"), link.get("gap_id"), link.get("store")),
        (None, None, None)
    );
    assert_eq!(link["code"][0].get("until"), None);
    // What a pair says of the variable that holds an object is said of
    // the object.
    let order = of(&model["objects"], "name", "Order");
    assert_eq!(
        (&order["pair"], &order["says"]),
        (&json!("orders"), &json!("The orders of tonight"))
    );
}

#[test]
fn what_a_contract_says_of_the_objects_is_told_with_where_each_text_is() {
    let model = told(&said());
    assert_eq!(model["problems"], json!([]));
    let take = &model["pairs"][1];
    assert_eq!(
        (&take["role"], &take["object"]),
        (&json!("Seat"), &json!("Order"))
    );
    let link = &take["links"][0];
    assert_eq!(
        (&link["role"], &link["gap_id"], &link["store"]),
        (&json!("precondition"), &json!("G1"), &json!("db"))
    );
    // The text goes on to the line that ends it, and those lines are told.
    assert_eq!(
        link["code"][0],
        json!({ "file": 0, "line": 2, "from": 2, "to": 20, "until": 4 })
    );
    let lines: Vec<u64> = (model["sources"][0]["lines"].as_array().unwrap().iter())
        .map(|line| line["n"].as_u64().unwrap())
        .collect();
    assert!((2..=4).all(|n| lines.contains(&n)), "{lines:?}");
    let order = of(&model["objects"], "name", "Order");
    assert_eq!(order["operations"][0]["label"], "Seat");
    assert_eq!(
        model["stores"],
        json!([{ "id": "db", "says": "The table of orders",
                 "code": [{ "file": 0, "line": 10, "from": 26, "to": 46 }] }])
    );
    assert_eq!(
        model["outside"],
        json!([{ "id": "import", "object": "Order", "kind": "outside",
                 "says": "Orders are imported", "role": "Import", "like": "take",
                 "note": "No check", "gap_id": "G2",
                 "code": [{ "file": 0, "line": 8, "from": 2, "to": 23 }] }])
    );
    assert_eq!(
        model["unverified"],
        json!([{ "property": "one-open", "says": "Two at once", "gap_id": "G1" }])
    );
    let contrast = &model["contrasts"][0];
    assert_eq!(
        (
            &contrast["property"],
            &contrast["object"],
            &contrast["same"],
            &contrast["gap_id"]
        ),
        (
            &json!("one-open"),
            &json!("Order"),
            &json!(false),
            &json!("G3")
        )
    );
    let guard = &contrast["guard"];
    assert_eq!(
        (
            &guard["in"],
            &guard["says"],
            &guard["at"]["line"],
            text(&guard["expr"])
        ),
        (
            &json!("free"),
            &json!("Every order"),
            &json!(22),
            "o.table != t".to_owned()
        )
    );
    assert_eq!(named(&guard["expr"], "o"), [("var", "Order")]);
    assert_eq!(contrast["read"]["at"]["line"], 73);
}

#[test]
fn the_object_a_pair_names_is_the_first_its_operations_are_of() {
    let mut contract = plain();
    contract["model"]["pairs"][1] =
        json!({ "id": "settle", "symbols": ["settle"], "object": "Bill" });
    let model = told(&contract);
    let first = |object: &str| {
        let operations = &of(&model["objects"], "name", object)["operations"];
        of(operations, "action", "settle")["primary"].clone()
    };
    assert_eq!((first("Order"), first("Bill")), (json!(false), json!(true)));
}

/// What `edit` makes of the contract names that is not there.
fn unpaired(edit: impl FnOnce(&mut Value), code: &str) -> (Vec<String>, Vec<String>) {
    let mut contract = said();
    edit(&mut contract["model"]);
    let project = built(&contract, SPEC);
    project.write("src/kitchen.ts", code);
    let unpaired = project.drawn("kitchen").model.unwrap().unpaired();
    (unpaired.code, unpaired.spec)
}

#[test]
fn a_text_of_the_code_that_an_object_names_and_is_gone_is_told() {
    let none: (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    assert_eq!(unpaired(|_| {}, CODE), none);
    let gone = |from: &str, to: &str| unpaired(|_| {}, &CODE.replace(from, to)).0;
    assert_eq!(
        gone("rows.forEach(insert);", "rows.map(insert);"),
        ["`rows.forEach(insert);` is not in src/kitchen.ts any more, for import"]
    );
    assert_eq!(
        gone("db.orders.add(table)", "db.orders.push(table)"),
        ["`db.orders.add(table)` is not in src/kitchen.ts any more, for db"]
    );
    // The text is there, and nothing near after it ends it.
    let (code, spec) = unpaired(
        |model| model["pairs"][1]["links"][0]["code"][0]["until"] = json!("} finally"),
        CODE,
    );
    assert_eq!(
        (code, spec),
        (
            vec![
                "no line of src/kitchen.ts begins with `} finally` in the 40 after `if \
                 (open(table)) {`, for take"
                    .to_owned()
            ],
            Vec::new()
        )
    );
}

#[test]
fn what_an_object_names_of_the_specification_that_is_not_there_is_told() {
    let spec = |edit: &dyn Fn(&mut Value)| unpaired(edit, CODE).1;
    assert_eq!(
        spec(&|model| model["outside"][0]["object"] = json!("Table")),
        ["kitchen.qnt has no object `Table`, for import"]
    );
    assert_eq!(
        spec(&|model| model["outside"][0]["like"] = json!("isOpen")),
        ["kitchen.qnt has no action `isOpen`, for import"]
    );
    assert_eq!(
        spec(&|model| model["pairs"][1]["object"] = json!("Stage")),
        ["kitchen.qnt has no object `Stage`, for take"]
    );
    assert_eq!(
        spec(&|model| model["pairs"][1]["links"][0]["store"] = json!("log")),
        ["the contract has no store `log`, for take"]
    );
    assert_eq!(
        spec(&|model| model["unverified"][0]["property"] = json!("none")),
        ["the contract has no property `none`, which `unverified` names"]
    );
    assert_eq!(
        spec(&|model| model["unverified"][0]["gap_id"] = json!("G9")),
        ["no link, entry of `outside` or contrast has the gap `G9`, which `unverified` names"]
    );
    // A gap of a contrast is one, as that of an entry of `outside` is.
    assert_eq!(
        spec(&|model| model["unverified"][0]["gap_id"] = json!("G3")),
        [""; 0]
    );
    assert_eq!(
        spec(&|model| model["unverified"][0]["gap_id"] = json!("G2")),
        [""; 0]
    );
    assert_eq!(
        spec(&|model| {
            model["contrasts"][0]["property"] = json!("none");
            model["contrasts"][0]["object"] = json!("Table");
            model["contrasts"][0]["guard"]["in"] = json!("busy");
            model["contrasts"][0]["read"]["has"] = json!("o.table > t");
        }),
        [
            "the contract has no property `none`, which `contrasts` names",
            "kitchen.qnt has no object `Table`, for contrasts of none",
            "`o.table != t` is not in `busy` of kitchen.qnt, for contrasts of none",
            "`o.table > t` is not in `oneOpenPerTable` of kitchen.qnt, for contrasts of none",
        ]
    );
}

#[test]
fn what_the_objects_of_a_contract_say_wrongly_is_a_problem_of_it() {
    let project = built(&said(), SPEC);
    let problems = |edit: &dyn Fn(&mut Value)| {
        let mut contract = said();
        edit(&mut contract["model"]);
        project.write("contracts/kitchen/contract.json", &contract.to_string());
        project.problems("kitchen")
    };
    assert_eq!(
        problems(&|model| {
            let again = model["stores"][0].clone();
            model["stores"].as_array_mut().unwrap().push(again);
        }),
        ["model.stores[1] (db): another has the id `db` too"]
    );
    assert_eq!(
        problems(
            &|model| model["outside"][0]["code"] = json!([{ "code": "../kitchen.ts", "has": "x" }])
        ),
        [
            "model.outside[0] (import): code: `../kitchen.ts` leaves the folder that holds `contracts`"
        ]
    );
    assert_eq!(
        problems(&|model| {
            model["stores"][0]["code"] = json!([{ "code": "src/kitchen.ts:1-2", "until": "}" }]);
        }),
        [
            "model.stores[0] (db): code: `until` ends what a text of `src/kitchen.ts` begins: say \
             that text in `has`"
        ]
    );
    assert!(problems(&|model| model["outside"][0]["kind"] = json!("inside"))[0].contains("inside"));
    assert!(
        problems(&|model| model["pairs"][1]["links"][0]["role"] = json!("cause"))[0]
            .contains("cause")
    );
}

#[test]
fn what_is_of_another_module_is_read_through_its_name() {
    let mut contract = plain();
    contract["model"] = json!({ "file": "kitchen.qnt", "main": "shop",
        "properties": { "one-open": "all_sent", "billed": "all_sent" } });
    let spec = "module store {
  type Order = { id: int, sent: bool }
  var orders: int -> Order
  var made: int
  action init = all { orders' = Map(), made' = 0 }
  action sends(id: int): bool = all {
    orders' = orders.set(id, { ...orders.get(id), sent: true }), made' = made,
  }
}
module shop {
  import store as Store
  var tries: int
  action init = all { Store::init, tries' = 0 }
  action send = {
    nondet id = Store::orders.keys().oneOf()
    val order = Store::orders.get(id)
    all { not(order.sent), Store::sends(id), tries' = tries + 1 }
  }
  action lose = all { Store::orders' = Map(), Store::made' = Store::made, tries' = tries }
  action step = any { send, lose }
  val all_sent = Store::orders.keys().forall(id => Store::orders.get(id).sent)
}
";
    let model = model_of(&built(&contract, spec));
    let send = of(&model["actions"], "name", "send");
    let pre = |text: &str| ("pre", text.to_owned(), "");
    let post = |text: &str| ("post", text.to_owned(), "");
    assert_eq!(
        clauses(send),
        [
            pre("not(order.sent)"),
            pre("Store::sends(id)"),
            post("tries' = tries + 1"),
        ]
    );
    assert_eq!(
        named(&send["clauses"][0]["expr"], "order"),
        [("var", "Order")]
    );
    assert_eq!(named(&send["clauses"][1]["expr"], "id"), [("var", "int")]);
    // A variable of another module is given a value, or stays, as one of
    // its own does.
    let lose = of(&model["actions"], "name", "lose");
    assert_eq!(clauses(lose), [post("Store::orders' = Map()")]);
    assert_eq!(lose["clauses"][0]["vars"], json!(["orders"]));
    let property = &model["properties"][0]["expr"];
    assert_eq!(named(property, "sent"), [("field", "bool")]);
}

#[test]
fn what_is_no_quint_gives_fewer_objects_and_no_error() {
    let cut: Vec<String> = (SPEC.char_indices())
        .step_by(7)
        .map(|(at, _)| SPEC[..at].to_owned())
        .collect();
    let odd = [
        "module a { var x: int -> action f = all { x' = x.put(",
        "module a { type T = { a: int, var t: Set[T] action f = t' = t.union(Set({ a: })) }",
        "module a { var x: Set[{ a: int }] action f = { nondet val = x' = x.map(( => }",
        "module a { action f = if (((((( else else all { any { f, f(, } } val v = v.v.v[.]( }",
        "module a { type T = T var t: T -> T action f = t' = t.get(t).get(t).keys().oneOf() }",
        "module a { def f(a: (b, => c) = a.map((x, => { ...x, ...: }) val v = ...... }",
    ];
    let deep = format!(
        "module a {{ val v = {}1{} }}",
        "(".repeat(5000),
        ")".repeat(5000)
    );
    let all = cut
        .iter()
        .map(String::as_str)
        .chain(odd)
        .chain([deep.as_str()]);
    for spec in all {
        let project = built(&said(), spec);
        let model = model_of(&project);
        assert!(model["objects"].as_array().unwrap().len() <= 4, "{spec}");
    }
}

#[test]
fn what_an_object_names_that_is_not_there_needs_attention() {
    let mut contract = said();
    contract["model"]["outside"][0]["object"] = json!("Table");
    let project = built(&contract, SPEC);
    project.write(
        "src/kitchen.ts",
        &CODE.replace("db.orders.add(table)", "db.orders.push(table)"),
    );
    let contract = project.drawn("kitchen");
    let told: Vec<(Needs, &str, Option<&str>, &[String])> = (contract.attention.iter())
        .filter(|one| one.kind == Needs::Stale)
        .map(|one| (one.kind, &*one.says, one.detail.as_deref(), &*one.of))
        .collect();
    assert_eq!(
        told,
        [
            (
                Needs::Stale,
                "The code paired with kitchen.qnt is not as the contract says, for db.",
                Some("`db.orders.add(table)` is not in src/kitchen.ts any more."),
                &["db".to_owned()][..]
            ),
            (
                Needs::Stale,
                "kitchen.qnt is not as the contract says.",
                Some("kitchen.qnt has no object `Table`, for import."),
                &[][..]
            ),
        ]
    );
}

/// The example people and agents write the objects of a model from reads.
#[test]
fn what_is_documented_of_the_objects_of_a_model_reads() {
    let documented = include_str!("../../../../../../docs/configuration.md");
    let (_, section) = documented
        .split_once("#### A model by its objects\n")
        .unwrap();
    let (_, example) = section.split_once("```json\n\"model\": {").unwrap();
    let (example, _) = example.split_once("```").unwrap();
    let contract = format!(
        r#"{{ "title": "Orders", "invariants": [{{ "id": "no-duplicate-order", "says": "One" }}],
            "model": {{ "file": "orders.qnt", "main": "now", {example} }}"#
    );
    let project = Project::with(&[("contracts/kitchen/contract.json", &contract)]);
    let told = project.drawn("kitchen").model.unwrap();
    assert_eq!(
        (
            told.stores.len(),
            told.outside.len(),
            told.unverified.len(),
            told.contrasts.len()
        ),
        (1, 1, 1, 1)
    );
    let link = &told.pairs[0].links[0];
    assert_eq!(
        (
            told.pairs[0].role.as_deref(),
            link.gap_id.as_deref(),
            link.store.as_deref()
        ),
        (Some("Place"), Some("G1"), Some("table"))
    );
}
