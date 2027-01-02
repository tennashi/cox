//! Contracts of a project: for one resource, or one family of
//! operations, what each operation, retry, cancel and fault is to do in
//! every situation (a state of the resource, and a view the party that
//! asks has of it), what always holds, how an unknown outcome is got out
//! of and by when, and which deliberate breaks the tests should catch.
//! They are read from the folder `contracts` of the project's folder and
//! of each repository's, a folder each (see [`crate::contracts::shelf`]), named as
//! traces are (see [`crate::contracts::named`]), each with what the checks of its
//! runs found, which is in the files of those checks, and what mutations
//! and other tools found, in its `evidence.json`, for the Contracts page,
//! on the stage and on the phone, and for `show_contract`.
//!
//! Every rule is here, behind [`any`], [`listed`] and [`told`]: the page
//! draws what it is told and judges nothing, so that the stage, the
//! phone and the agent are told the same. Reading works out no verdict:
//! it tells what the evidence says. The one verdict Cox works out is of
//! a trace checked against its contract ([`crate::contracts::check`], judged by
//! `judge` here), which is kept beside the trace alone.
//! What reading works out is what the table
//! decides and leaves undecided, which situations the rules reach,
//! whether each unknown situation has a way out within a deadline, and
//! whether each record still holds of the code as Git has it. A contract
//! reads alone, in a project with no map and no trace.
//!
//! - [`table`] is what the contract says, resolved, and what follows
//!   from it alone.
//! - [`recovery`] is the ways out of unknown situations.
//! - [`evidence`] is what the tools wrote.
//! - [`fresh`] is Git and the files of the checkout: whether a record
//!   still holds.
//! - [`grounds`] is the code that a contract of a pattern rests on.
//! - [`model`] is a contract's Quint model beside that code.
//! - [`drawn`] is what the page draws, and the one place it is worked
//!   out.
//! - [`attention`] is what of that a person is to look at first.

mod attention;
mod bound;
mod drawn;
mod evidence;
mod fresh;
mod grounds;
mod judge;
pub(crate) mod model;
mod patterned;
mod recovery;
mod table;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use sha2::{Digest as _, Sha256};

pub use self::attention::{Attention, Headline, Needed, Needs};
pub(crate) use self::bound::{
    Bound, OfModel, OfPattern, Patternless, Stamp, Unbound, bound, hash_named, hash_of, home_named,
    of_model, of_pattern,
};
use self::drawn::Drawing;
pub use self::drawn::{
    At, Cell, Cells, Column, Contract, Decided, Does, EvidenceIs, EvidenceNote, Exit, Finding,
    FreshnessNote, Group, Invariant, ItemKind, Matrix, Met, Mutation, Named, Next, Outcomes, Owed,
    PathDrawn, Proof, Protected, Record, Recovery, Row, Rule, Shown, Situations, Summary, Tally,
    Unknown, Unknowns, Way, When,
};
use self::evidence::Evidence;
pub(crate) use self::evidence::{BY, Key, has_none, replaced_keeping};
pub use self::evidence::{Baseline, Orphan, Outcome};
use self::fresh::{Facts, Measured, Watch};
pub use self::fresh::{Fresh, Misplaced, Why};
pub use self::grounds::{Excerpt, Line, Rests, Watched};
pub use self::judge::Given;
pub(crate) use self::judge::{Unfit, Walk, millis, span};
pub use self::model::Model;
pub(crate) use self::model::{
    Checker as ModelChecker, Ending as ModelEnding, checker_of as model_checker_of,
    computed_of as model_computed_of, temporal_of as model_temporal_of,
};
pub(crate) use self::model::{
    Declared as ModelDeclared, INIT as TAKES_INIT, In as ModelIn, LinkSaid as ModelLink,
    Observed as ModelSeen, PairSaid as ModelPair, Place as ModelPlace, Ran as ValRan,
    STEP as TAKES_STEP, Said as ModelSaid, Seeks as ValSeeks, Spec as ModelSpec,
    SpotSaid as ModelSpot, SwitchCell, TAKEN, Taken as ModelTaken, Takes as ModelTakes, Unpaired,
    VAL_RUN, Words as ModelWords, plain_flags_of, switch_judged, switches_of, takes_of,
    val_runs_of, vals_of, vals_written,
};
pub(crate) use self::model::{
    Is as ValIs, ModelSwitch, Module as ModelModule, SwitchOff, Switched,
};
pub(crate) use self::model::{PlainFlag as ModelPlainFlag, ReachSaid as ModelReach};
pub use self::patterned::Patterned;
pub use self::table::{By, Kind};
pub(crate) use self::table::{Deadline, MutationSaid, id_wrong, path_wrong};
use crate::contracts::named::{Kept, Project, stamp, stats, tagged};
use crate::contracts::pattern::Pattern;
use crate::contracts::refs::{Atlas, Link};
use crate::contracts::shelf::{self, CONTRACT, CONTRACTS, Home};
use crate::contracts::trace::{Which, quoted};
use crate::map::ael::contract::Written;
use crate::settings::DIRECTORIES;

/// What the file of a contract's evidence ended in before a contract had
/// a folder of its own.
pub(crate) const EVIDENCE_BEFORE: &str = ".evidence.json";

// The form of a contract, part by part, so that [`FORMAT`] and
// [`MODEL_FORMAT`] say what they share in the same words.

macro_rules! folder {
    () => {
        r#"A contract is a folder of `contracts` in the project's folder, or in a repository's, with all that is of it:

- `contracts/<name>/contract.json`: what a resource's operations are to do in each situation, written and reviewed by people.
- `contracts/<name>/runs/`: its runs, each a trace `<run>.json` (or `<run>.itf.json` and a lens) with what a check found of it beside it, in `<run>.check.json`, which Cox writes.
- `contracts/<name>/evidence.json`: the results of its mutations, and what other tools found, written by the tools that ran them.
- `contracts/<name>/<model>.qnt`: its own Quint model, if it has one, which `contract.json` names in `model`, with the `.qnt` files it imports, which may be elsewhere in the project's folder.
- `contracts/<name>/model/`: the runs of its model, and what Quint found of it: in `vals.jsonl`, each `val` in each module that was run, with the steps of a run that breaks it there, or that reaches it, of a `val` of `reaches`, each step its action, what the action picked and what it changed, and in `itf/<module>.<val>.itf.json` that run as Quint wrote it. A line with `off` is of that module with the switch it names given `false`, and its run is in `itf/<module>.off-<switch>.<val>.itf.json`. A line that TLC found, of a model searched in every state, says `checker`, how many `distinct_states` the search came to and how the run ends, as `ending`; each of its steps has all of the `state` too, and it has no run in `itf`. Cox alone writes it, and writes it anew each time.

The page works out no verdict: it shows what the checks and the evidence say, and whether the code changed since.
"#
    };
}

macro_rules! table {
    () => {
        r#"{
  "title": "Place an order",
  "paths": ["src/orders/"],
  "see": [{ "state": "orders" }],
  "states": ["absent", "placed"],
  "views": ["none", { "id": "unknown", "unknown": true }, "placed"],
  "start": { "state": "absent", "view": "none" },
  "events": [{ "id": "place", "kind": "operation" }, { "id": "retry", "kind": "retry" },
             { "id": "lost-answer", "kind": "fault" }],
  "rules": [
    { "id": "place-new", "when": { "state": "absent", "view": "none" }, "on": "place",
      "expect": { "answer": "201 Created", "next": { "state": "placed", "view": "placed" } } },
    { "id": "lost-after-commit", "when": { "state": "absent", "view": "none" }, "on": "lost-answer",
      "expect": { "answer": "201, lost", "next": { "state": "placed", "view": "unknown" } } },
    { "id": "retry-after-commit", "when": { "state": "placed", "view": "unknown" }, "on": "retry",
      "expect": { "answer": "200 OK: the stored answer", "next": { "view": "placed" } } },
    { "id": "retry-needs-a-first", "when": { "view": "none" }, "on": "retry",
      "impossible": "A retry resends a request the client sent." }
  ],
  "invariants": [{ "id": "one-order-per-key", "says": "A key holds at most one order." }],
  "recovery": [{ "id": "retry-same-key", "from": { "view": "unknown" }, "by": "retry", "on": "retry", "within": "24h" }],
  "mutations": [{ "id": "skip-key-lookup", "breaks": "Insert without looking the key up.",
                  "at": "src/orders/service.ts:44", "protects": ["one-order-per-key"], "fail": ["orders::retry_twice"] }]
}

- `states` are what is true of the resource; `views` what the party that asks can tell of it from the answers it got: each an id, or `{id, name, unknown: true}` for an outcome that party cannot tell. The matrix is every state × view × event. `start` is the situation, `{state, view}`, or the list of them, that it starts in. A contract of `invariants` alone leaves all three out, and has no matrix.
- A rule decides cells: `when` (`state`, `view`: an id, a list, or left out for any) and `on` (an event, a list, or left out for any), then `expect: {answer, next}` (what `next` leaves out stays) or `impossible: <why>`. One cell, one rule: two rules on a cell is a problem, unless both say impossible. A cell no rule decides is undecided, and shown so.
- `events[].kind`: `operation`, `retry`, `cancel` or `fault`; a retry may say the operation it `retries`. A rule on a fault says what holds after the request sent in that situation broke so.
- `recovery`: ways out of unknown situations. `from` is what the stuck party sees, so a way out is checked in every state behind that view. `by` is `query`, `retry`, `takeover`, `wait` or `person`; `on` the event taken, which the rules must decide there and which must lead out of the unknown (or to another unknown that has a way out); `by: person` with no `on` hands it to a person. `within` is the deadline: `500ms`, `30s`, `5m`, `24h`, `2d`. Every unknown situation the rules reach is to have a way out within a deadline.
"#
    };
}

macro_rules! common {
    () => {
        r#"- `mutations`: deliberate breaks of a guard. `protects` names the rules, invariants or ways out the guard is for, `fail` the tests that should fail with it broken.
- `paths`, and the files that write a `{state}` the contract or an item names in `see`, are what make evidence stale. A rule and an invariant may give `paths` of their own. What is in a contract's folder beside `contract.json` is never watched.
- Every path is written from the folder that holds `contracts`: `paths`, a rule's or an invariant's `paths`, a mutation's `at`, and `{"code"}` in `see`. A contract of the project's folder says the `repository` it is measured in, and writes that repository's files as `directories/<repository>/src/orders/`; a repository's own contract writes `src/orders/`. What is watched, and the files that made a record stale, are told as written. A path written from the repository's top by mistake is not read, and is told with what to write instead.
- `see`, on the contract, a rule, an invariant or a way out: `{"node"}`, `{"line": [from, to]}`, `{"state"}`, `{"place"}` of the map `map` names (the project's first unless given), or `{"code": "path:line"}`.
- The ids of rules, invariants, ways out and mutations are letters, digits, `-`, `_` and `.`, and no two of them are the same.
"#
    };
}

// The rest of `table`, which `common` comes before in [`FORMAT`].
macro_rules! table_also {
    () => {
        r#"- Also: `about`, a paragraph on the contract; `name` on a state, a view or an event, what the page calls it; a rule's `note`; a way out's `says`. A key that is none of these is a problem, in a contract and in a record.
"#
    };
}

macro_rules! pattern {
    () => {
        r#"A contract of a verification pattern has no states and no rules. It says what must hold of each intent and how the code goes about it, and Cox works out in which situations each is to be tried, what the contract's own rules come to there, and how a run is judged. The one there is, `idempotent-retry`, is an operation that is sent again when no answer comes. Use it for such an operation instead of writing the table:

{
  "pattern": "idempotent-retry",
  "title": "Place an order",
  "paths": ["src/orders/"],
  "operation": "POST /orders",
  "subject": { "id": "intent", "says": "One wish of a customer to order" },
  "invariants": [
    { "id": "no-duplicate-order", "says": "One wish makes no second order", "keeps": "at_most_once", "of": "order" },
    { "id": "no-dropped-order", "says": "Who is told that the order is placed has one", "keeps": "once_acknowledged", "of": "order" },
    { "id": "order-and-receipt-match", "says": "Each order has its receipt email", "keeps": "matches", "of": "receipt", "per": "order" }
  ],
  "world": {
    "person": { "id": "customer", "name": "Customer", "new_intent_same_body": true, "same_body_elsewhere": false, "retry_on_error": { "is": "manual", "within": "10m" } },
    "client": { "id": "client", "name": "Shop page", "place": "browser", "identifies_intent": "none", "double_tap_guard": true, "timeout": "10s", "auto_retry": 0 },
    "network": { "faults": ["request_lost", "answer_lost_closed", "answer_lost_silent"] },
    "server": { "id": "api", "name": "Orders API", "place": "server",
                "dedup": { "match_by": "body", "window": "24h",
                           "when": { "is": "undelivered_only", "says": "Only an answer it saw was not delivered is given again",
                                     "why": "The same books may be ordered again on purpose.",
                                     "at": { "code": "src/orders/rules.ts:22-26", "has": "replays: \"undelivered\"" } } },
                "same_tx": true }
  },
  "grounding": {
    "counts": [{ "id": "order", "name": "Order", "effect": "commit", "reads": "`GET /orders`" },
               { "id": "receipt", "name": "Receipt email", "effect": "irreversible", "reads": "`outbox.length`" }],
    "ran_with": [{ "name": "Database", "is": "SQLite in memory" }],
    "inputs": [{ "stands_for": "disconnect", "by": "`AbortController`" }],
    "real": [{ "id": "service", "name": "`service.ts`", "says": "Looks for a kept answer, then does the work", "at": { "code": "src/orders/service.ts:40-52" },
               "reacts": { "answer-lost-closed": { "says": "Finds the answer it kept" } } }]
  }
}

- `subject`: what one intent is, however many times it is sent; `note` says more. `invariants`: the properties. `keeps` is `at_most_once` (an intent makes no more than one `of`), `once_acknowledged` (an intent whose answer was read has one or more) or `matches` (there are `times` of `of`, one unless given, for each `per`). `of` and `per` are ids of `grounding.counts`.
- `world`: the switches, each of them to be said. `person`: `new_intent_same_body` (the same is asked for again on purpose), `same_body_elsewhere` (another terminal asks for the same), `retry_on_error`: `manual`, with how long after the first send they still send again as `within` (no limit unless given), or `never`. `client`: `identifies_intent`: `none` or `key_per_intent`; `double_tap_guard`; `timeout`; `auto_retry`, how many times. `network.faults`: of `request_lost`, `answer_lost_closed` (the server sees the client gone), `answer_lost_silent` (the connection still looks open to it), `request_late` (handled after the client gave it up) and `request_twice`. `server.dedup`: `match_by`: `body` or `key` (which needs `key_per_intent`); `window`, how long it looks back for the answer it kept; `when`, which kept answer it gives again: `undelivered_only` (one it saw was not delivered), `any` or `never`. `same_tx`: all that a request makes is written at once.
- A switch is its value, or `{is, says, why, at}`: what it means here, why, and the lines it was read from, `{"code": "path:22-26"}` or a list of them. `has` is a text those lines are to have, and Cox tells when they do not: name one for each place outside the repository the contract is measured in, which no path of `paths` can watch. `"comment": true` says the ground is a comment. Read each switch from the code, and ask the human what the code does not say. Say what the code does, and not what it should do.
- `grounding`: `counts`, what a test counts, each `commit` or `irreversible`, read back as `reads` says; `ran_with`, what the runs were made with; `inputs`, what plays the `client`, the `network`, the `disconnect` or the `clock`; `real`, the parts of the real code they go through, and how each `reacts` in a scenario.
- From the switches follow the scenarios: `normal`, `request-lost`, `answer-lost-closed`, `answer-lost-silent`, `request-late`, `request-twice` (also when there is no `double_tap_guard`), `resend-late`, `same-again` and `other-terminal`. Each property in each scenario that tries it is a target of evidence, as `no-duplicate-order.answer-lost-silent`, and so is the property alone. A mutation's `protects` names either.
- `about`, `repository`, `map`, `see`, `paths` and `mutations` are as above. The form with `client`, `server`, `effects` and `faults` at the top is the one before this, and is refused with where each key went.
- `check_contract` with `model`, or `cox --check <contract> --model`, tries each property in each scenario on the pattern's model, before there is code, and writes a run of each in `model/`: no evidence. With `test_helper`, or `cox --check <contract> --test-helper <file.ts>`, it writes the helper that plays every scenario against the real server in the project's tests, and writes each run as a history, `<contract>/<run>.jsonl`, to be checked with `history`.
"#
    };
}

macro_rules! properties {
    () => {
        r#"A contract of properties says what must stay true of the objects the project keeps, as `invariants`, with a Quint model of how they change, as `model`:

{
  "title": "Place an order",
  "about": "An order is placed once, however often it is sent.",
  "paths": ["src/orders/"],
  "invariants": [{ "id": "no-duplicate-order", "says": "One wish makes no second order" }],
  "mutations": [{ "id": "skip-recent-lookup", "breaks": "Insert without looking for a recent order.",
                  "at": "src/orders/service.ts", "protects": ["no-duplicate-order"], "fail": ["orders::retry_twice"] }],
  "model": { "file": "place_order.qnt", "main": "place_order_now", "properties": { "no-duplicate-order": "noDuplicateOrder" } }
}

- `invariants`: the properties, each `{id, says}`, with `paths` and `see` of its own if it has them. `says` is one plain sentence of what never happens, or of what always holds.
- `title` is what the page calls the contract, `about` a paragraph on it. A key that the form does not have is a problem.
"#
    };
}

macro_rules! model {
    () => {
        r#"// place_order.qnt
module place_order {
  const DEDUP: bool
  pure val MOST = 3
  type Order = { intent: int, body: str, at: int }
  var orders: Set[Order]
  var clock: int
  val recent = orders.filter(o => o.at > clock - 30)
  action init = all { orders' = Set(), clock' = 0 }
  action place = {
    nondet intent = Set(1, 2).oneOf()
    all {
      clock < MOST,
      DEDUP implies recent.forall(o => o.intent != intent),
      orders' = orders.union(Set({ intent: intent, body: "books", at: clock })),
      clock' = clock + 1,
    }
  }
  action step = place
  val noDuplicateOrder = orders.forall(a => orders.forall(b => a.intent != b.intent or a == b))
  val hasOrder = orders.size() > 0
}
module place_order_now { import place_order(DEDUP = true).* }

"model": {
  "file": "place_order.qnt",
  "main": "place_order_now",
  "checker": "tlc",
  "properties": { "no-duplicate-order": "noDuplicateOrder" },
  "reaches": { "no-duplicate-order": [{ "val": "hasOrder", "scene": "place_order_now" }] },
  "actors": [
    { "id": "shop", "name": "Shop", "role": "system", "module": "place_order", "map": "shop",
      "states": [{ "var": "place_order::orders", "kind": "persist", "says": "The orders it keeps" }] },
    { "id": "page", "name": "Shop page", "role": "outside",
      "observes": [{ "name": "Orders listed", "var": "place_order::orders", "says": "The orders the page lists" }] },
    { "id": "customer", "name": "Customer", "role": "person", "note": "Asks for an order, and reads the page" } ],
  "boundaries": [
    { "id": "page-shop", "from": "page", "to": "shop", "direction": "both", "sync": "sync", "irreversible": false,
      "evidence": {
        "direction": { "abstract": "`place` is the request, and its answer is the order listed", "basis": "The page asks, and the shop answers", "refs": ["src/orders/service.ts:1-7"] },
        "sync": { "abstract": "`place` is one step", "basis": "The page waits for the answer", "refs": ["src/orders/service.ts:1"] },
        "irreversible": { "abstract": "An order is in `orders` until it is taken out", "basis": "An order can be cancelled", "refs": ["src/orders/service.ts:6"] } },
      "faults": [
        { "name": "Sent again", "status": "active", "detail": "`place` is taken again for an intent that has an order",
          "basis": "The page sends again when no answer comes", "refs": ["src/orders/retry.ts:1"], "actions": ["place"] },
        { "name": "Request lost", "status": "off" } ] } ],
  "actions": { "place": { "from": "page", "to": "shop", "role": "external", "label": "Place an order", "boundary": "page-shop" } },
  "stores": [{ "id": "orders-table", "says": "The table of orders", "code": [{ "code": "src/orders/schema.sql", "has": "CREATE TABLE orders" }] }],
  "pairs": [
    { "id": "order", "symbols": ["Order", "orders"], "says": "An order that was placed", "code": { "name": "Order", "type": "interface" }, "see": [{ "state": "orders" }],
      "links": [
        { "says": "What was ordered", "role": "structure", "quint": [{ "in": "Order", "has": "body: str" }], "code": [{ "code": "src/orders/types.ts", "has": "lines: readonly Line[]" }] },
        { "says": "The intent", "quint": ["intent: int"], "gap": true, "gap_id": "G1", "note": "No field has it", "tag": "Model only", "symbols": ["Order.intent"] } ] },
    { "id": "place", "symbols": ["place"], "object": "Order", "role": "Place",
      "links": [
        { "says": "No order of the intent in the last 30 seconds", "role": "precondition", "quint": [{ "in": "place", "has": "recent.forall(o => o.intent != intent)" }],
          "code": [{ "code": "src/orders/service.ts", "has": "if (await recentOrder(intent)) {", "until": "}" }] },
        { "says": "The order is kept", "role": "stored", "store": "orders-table", "quint": [{ "in": "place", "has": "orders' = orders.union" }],
          "code": [{ "code": "src/orders/service.ts", "has": "await insertOrder(order)" }] },
        { "says": "A retry inserts without looking", "role": "unguarded", "gap_id": "G2", "code": [{ "code": "src/orders/retry.ts", "has": "await insertOrder(again)" }] } ] } ],
  "outside": [
    { "id": "import", "object": "Order", "kind": "entry", "like": "place", "says": "The nightly import places orders", "gap_id": "G3",
      "code": [{ "code": "src/orders/import.ts", "has": "rows.forEach(insertOrder)" }] } ],
  "contrasts": [
    { "property": "no-duplicate-order", "object": "Order", "same": false, "says": "The guard looks at 30 seconds, the property at every order", "gap_id": "G4",
      "guard": { "in": "recent", "has": "o.at > clock - 30", "says": "The orders of the last 30 seconds" },
      "read": { "in": "noDuplicateOrder", "has": "orders.forall(a =>", "says": "Every order" } } ],
  "unverified": [{ "property": "no-duplicate-order", "says": "Two requests at once", "note": "The model takes one step at a time", "gap_id": "G2" }],
  "assumptions": [
    { "id": "clock", "symbols": ["clock"], "state": "substituted", "test": "A fake clock",
      "links": [{ "says": "When an order was placed", "quint": [{ "in": "place", "has": "at: clock" }], "code": [{ "code": "src/orders/service.ts", "has": "Date.now()" }] }] } ],
  "observed": [{ "id": "orders", "quint": "orders.size()", "by": "`GET /orders`", "says": "Orders" }]
}

- `file` is a `.qnt` file of the contract's folder. It may take modules from other `.qnt` files of the project's folder, as `import retry.* from "../shared/retry"`: the path is from the folder of the file that imports, without `.qnt`. `main` is the module that gives every constant its value; `properties` the `val` that says each invariant, by its id.
- `scenes`, which is left out unless the human asks for one: the other modules of the model to run beside `main`, each `{module, says}`. `main` is the one module that is the system as it is, with its real faults and every switch `true`, and is run without being listed. Write no module of a day on which nothing fails to show that a property is not empty: `reaches` shows that. Write no module with a guard taken out, as `place_order(DEDUP = false)`: Cox turns each switch off itself, and a scene that breaks a property is told on the Map as the contract broken. Add a scene only when the human asks to set two designs beside each other, or to keep a second run that the first hides. Each `val` is tried in each scene, and `says` is what happens in it.
- `reaches`, which may be left out: by an invariant's id, the `val`s of the model that each say a state the invariant speaks of, as that there is an order. They are `val`s of their own, and none of `properties`. Where the invariant holds, a run is looked for that comes to each: with none, it may hold only because nothing happened, which is a warning and no break. One written as `{ "val": "hasOrder", "scene": "place_order_now" }` in place of the `val` alone is looked for in that module only, which is `main` or one of `scenes`, and whether the invariant holds there or breaks: write it so, with `main`, so that the run that shows what the invariant speaks of is kept where the invariant breaks too.
- `checker`: write `"tlc"`, TLC, which searches every state the model comes to, and needs `java` and the Apalache that Quint fetches. `"sim"` is Quint's simulator, which tries runs and proves nothing. Left out, it is the simulator, or TLC when a property is a `temporal`: a `temporal` says that something comes to happen, as `always(queued implies eventually(printed))`, and no run of the simulator breaks one. A run that breaks a property in such a search ends as `"violation"`, in a state that breaks it, as `"stuttering"`, with nothing more to happen, or as `{"loop_to": N}`, going back to the state of step N forever.
- Keep the search finite, and small. Give every counter, every number of sends and every set that grows a bound of its own, as `clock < MOST` above, which holds whatever a switch is: Cox searches the model again with each switch `false`, and a bound that only the guard kept lets that search go on without end. Begin with one or two of each thing and one fault, and widen them while a search stays within some tens of thousands of states and a minute.
- A `temporal` needs fairness. Say it of one or two actions that gather the steps that are to come, as `action progress = any { deliver, answer }` with `weakFair(progress, vars)`, and not of four or more actions with a `weakFair` each, which makes the search long. Such an action is named in the fairness alone: `step` still calls each action by its own name.
- A switch is `const DEDUP: bool` in the module of the system, with `DEDUP implies X` as a clause of an action by itself, and never inside an `if` or a `filter`. `main` gives it `true`, as `import place_order(DEDUP = true).*` above, or `import OesImpl(GUARD = true) as OesImpl from "./oes_impl"`.
- `shared`, which may be left out: files of JSON that say `actors`, `boundaries` and `actions` once for the contracts that speak of the same ones, each by its path from the contract's folder, as `"shared": ["../shared/shop_page.json"]`, beside the `.qnt` files they are of, which the model imports. What the contract says itself of an actor or a boundary of the same `id`, or of an action of the same name, stands in place of the file's. A folder of such files alone, with no `contract.json`, is no contract.
- `actors`, `boundaries` and `actions`: what the model is of, for the page to show its structure and to draw a run in lanes. An actor is `{id, name, role}` with `role` one of `system`, what the contract is of; `outside`, a device, a service or a client that it speaks with; and `person`, who starts things and sees what comes of them. It may say its `module` of the model; its node of the Map as `map`; the variables that are its `states`, each `"Module::var"`, or `{var, kind, badge, says, note}` with `kind` one of `persist`, `volatile`, `config`, `observed`, `outbound` and `inbound`; what is seen of it from outside as `observes`; its own `faults`, as its being restarted, each as a boundary's; and a `note`. A `person` has `id`, `name`, `role`, `map`, `observes` and `note` alone: no `module`, no `states`, and no boundary. Name in `states` what the domain speaks of, and no counter that only keeps the search finite. A variable of a `type` of variants, as `type Status = Queued | Printed`, is drawn as a state machine.
- `observes`: each `{name, var, says}`, with `var` a variable as `Module::var`, or a `val` with no argument that is computed of a state. Say each thing that is seen once among all the actors, on the `person` or the `outside` that sees it, by the module that has it, and write no `val` in `main` that only repeats it. A computed `val` is told in a run only where a property or a `val` of `reaches` uses it: Quint leaves out of the search what nothing uses.
- A boundary is `{id, from, to, direction, sync, faults}` between two actors that are no `person`, with `direction` `one_way` or `both`, and `sync` `sync` or `async`. It may say `map`, the two nodes it runs between; `irreversible`, `true` where what crosses it cannot be taken back, as paper printed; its `module` and `states`, what is on its way; and `evidence`, why the model takes it so, by each of `direction`, `sync` and `irreversible`: `{abstract, basis, refs}`, how the model says it, what of the real thing makes it so, and the lines of the code that show it. Give all three. A fault is `{name, status}`, with `status` `active` when the model does it, `partial` when it does a part of it, and `off` when it does not. It may say its `detail`, its `basis` and `refs`, as evidence does, and `actions`, the actions of the model that are it, so that the page lights it at a step of a run that takes one. Write no `protocol`, no `correlation` and no `handled_by`, which the page shows none of, and give a fault no `id`: an action names it by its `name`.
- `actions` says, by an action's name, `{from, to, role, label}`: the actors it passes between, `role` one of `system`, `external`, `fault` and `bad`, the step that breaks the property, and what the page calls it. It may say the `boundary` it crosses, by id; `"reply": true` of an answer, which is drawn with a dashed arrow; `"lost": true` of what does not arrive; and the `fault` it is, by the fault's name. Its `code` is the functions of the code that the step enters, in the order they run, each as a link's `code` is, by the line that declares it, and never by a guard in it: the page starts there to draw what the step does in a box that is expanded. Where one hands over by a channel, a wire or another process, name what takes it as the next, as `[sender, receiver]`. Give `[]` of a step that no code of ours does, as a crash: without `code`, the page goes by the links of the pairs. Above each `action` of the `.qnt` files, write a `//` comment that says it in plain words: the page shows it with the action.
- Two modules that `main` imports are not to declare a `var` of one name, as `outbound`: Quint 0.35 refuses such a model, saying that the variable is updated twice. And where two files of `shared` give an action one name, as `dropOutbound`, what one says of it silently stands in place of the other's. So begin the variables of a boundary's module, and its actions in the JSON, with the boundary's name, as `printerOutbound` and `printerDropOutbound`. Where files of `shared` that are not yours to change collide so, write the boundary again in the contract's folder under such names, say its boundary and its actions in `contract.json`, and tell the human that the shared files are to be put right.
- The page reads the model by its objects, from the `.qnt` files alone: a type of records that a variable keeps, or a variable that keeps no records and that an action changes by itself, each with the actions that create, change or remove it. An object goes by the name of its type: above it is `Order`, and never `orders`, the variable that keeps the orders. A clause `SWITCH implies X` is shown as `X` when `main` gives the constant `SWITCH` the value `true`.
- `pairs` are your own code, `assumptions` what is taken for granted of libraries and of what is around: an assumption has every key of a pair, `links` too. `symbols`: the definitions it is of, by their names in the model, each a `const`, a `type`, a variant of a type, a `var`, a `val`, a `def` or an `action`, or a field as `Order.intent`; the first is the one shown. `says` and `why`: what it means here, and why it is so. `code`: what the code calls it, `{name, type}`. `see`: where it is on the Map, each an id that the Map has; leave it out of a project with no Map. `switches` and `scenarios`: of a pattern's contract, those it decides. `state`, of an assumption alone: `unconfirmed` (nobody tried it on the real thing) or `substituted` (a test puts something else in its place). `test`: how a test has it.
- A pair may say its `role`, what the page calls its operations in place of create, update or remove, and the `object` they are of first, when that is not the first of them in the file. `object`, here, in `outside` and in `contrasts`, is the name of an object as above.
- `links`: what in the model is what in the code, one by one: what it `says`, the texts of the model as `quint`, and the texts of the code as `code`. Write no line number: Cox finds where each text is now, and follows it as the files change. Copy each text from its file as it is there.
- A text of `quint` is to be in the model's files once: a string, as `"intent: int"`, or `{"in", "has"}`, where `has` is to be once in the lines of `in`. `in` is the name of a definition, of any kind that `symbols` may name but a variant or a field, or else of a module. When a text is there more than once, name the definition it is in, or say more of its line.
- `quint` may be left out, or `[]`: write it so when the model has nothing that the code of the link stands for, as for a link of the `role` `unguarded`, which the page marks “No check”. Name no other line of the model in its place.
- A text of `code` is `{"code": "<file>", "has": "<text>"}`: the file, written as every path of the contract is, and a text that is in it once, and not as a part of a longer name. `until` beside `has` says how the line begins that ends what `has` begins, without the spaces before it: Cox shows the lines from `has` to the first such line, which is to be at most 40 lines below. `"comment": true` says that the text is a comment, which no run follows.
- Only when a text is in its file more than once and more of its line does not tell it apart, say the lines to look in first, beside `has`: `{"code": "src/orders/rules.ts:22-26", "has": "return null"}`. Cox still finds the text when it moves out of those lines, if it is then in the file once. Lines with no `has` are those lines whatever they come to say: write none.
- Each file of `code`, in a link, in `actions`, in `stores` and in `outside`, is to be under one of `paths`, of the contract or of an invariant: only so does a change of it make the evidence stale. A check does not refuse a file that is not, and the page tells it as what needs attention, to be added to `paths`. A file of another repository than the one the contract is measured in cannot be in `paths`: the text it is named by is what is watched of it.
- `gap` says that the code has nothing for it: such a link has no `code`, and `note` and `tag` say so in words. `symbols`, of a link, names what of the pair it is of, when not all.
- A link may say its `role`, what the code is to the model: `precondition`, `result`, `stored`, `structure`, `reference`, or `unguarded`, code that changes without asking for what the model asks for; its `gap_id`, the gap that it is, as you number them, as `G1`; and its `store`, the `id` of the one of `stores` the code goes through.
- `stores`: where the code keeps what the model has as its variables, each `{id, says, code}`, with `code` texts as a link's.
- `outside`: what the code does to an object that the model has no action for, each `{id, object, kind, says, role, like, note, gap_id, code}`. `kind` is `entry`, another way into an operation of the model, or `outside`, an operation the model has none of; `like` is the action of the model it is most like; `role`, here, is what the page calls it, in your words.
- `contrasts`: where an operation and a property look at an object differently, each `{property, object, guard, read, same, says, gap_id}`. `property` is an invariant's id. `guard` is the text of the model the operation asks for, `read` the text the property reads, each `{in, has, says}`: the definition it is in, as for a text of `quint`, the text it has there once, and what that says. `same` says whether the two look at the same.
- `unverified`: what no run of the model or of the code tells of a property, each `{property, says, note, gap_id}`: `property` is an invariant's id, `gap_id` that of the link, the entry of `outside` or the contrast it is about.
- `observed`: what a test reads, each `{id, quint, by, says}`: `by` what, and the expression of the model it is.
- A check of the contract is refused, and writes nothing, while `model` names what is not there: a text of the code or of the model that is gone, or there more than once, a definition, an object, an action as `like`, a store, a property, a gap, a module of `scenes`, a `val` of `reaches` or its `scene`, or an id of the Map. It says each, with the pair it is of.
- `check_contract` with `model`, or `cox --check <contract> --model`, has Quint look for a run that breaks each `val` of `properties`, in `main` and in each of `scenes`, and, where a `val` holds, for a run that reaches each `val` of `reaches`, or in its `scene` alone for one that names a scene, and writes what it found in `model/`. A switch is a constant of the model that something holds only with, as `DEDUP implies …`: for each that a module gives `true`, the module is run once more with it given `false`, for the `val`s that hold there, in a module Cox makes and you do not write. A `val` that breaks so shows what the switch guards, and is no break of the contract: it is not tried without that switch in the modules after, which are run in the order `main`, then `scenes`. A `bool` constant that is `true` and used before no `implies`, as in `if (CHECKED and …)`, is no switch and is never turned off: the check says so in a `note:`, which is no warning. A switch that no `val` breaks without is a warning, and no failure; one that every `val` breaks with, in each module that gives it `true`, is not decided. It names the action of each step of such a run. A step has no name where its action is an `any { … }` itself: make each branch an action of its own name, so that the run can be played in the code. With the simulator it is a sample of runs and no proof, and with either it shows nothing of the code, so it is no evidence.
- A run in `model/itf/*.itf.json` is ITF: each of its `states` has the action that led to it as `mbt::actionTaken`, what that action chose as `mbt::nondetPicks`, and each variable of the model under its modules' names, as `place_order_now::place_order::orders`, in ITF's words: a number is an object of `#bigint`, a set of `#set`, a map of `#map`, a tuple of `#tup`, and a variant one of `tag` and `value`. To play a run in the code, do each step's action with what it chose, work out each `quint` of `observed` in that step's state, and compare it with what the code shows by its `by`.
"#
    };
}

macro_rules! checks {
    () => {
        r#"`check_contract`, or `cox --check <contract>` in a shell, checks every run against the contract; `<contract>/<run>` checks one. What it found is in each run's `<run>.check.json`: a record for each rule, invariant and way out the run showed, with what it saw as the reason. With `history`, each file is taken in as the run of its name, and the runs taken in before that are not made again are deleted. `mutation`, or `cox --check <contract> --mutation <id> <killed|survived|not_run> --diff <file>`, writes a mutation's result into the evidence, once a script ran the tests with the guard broken, and says which tests failed without the break too: `baseline_failed`, a list that is `[]` for none, or `--baseline-failed <test>` for each and `--baseline-passed` for none.
"#
    };
}

macro_rules! history {
    () => {
        r#"A run of the code is a history: JSON Lines, a header line and then a step a line, which `check_contract` with `history`, or `cox --check <contract> --history <file>...`, takes in as the run of its file's name. A contract of properties has no table of states, so its binding names the contract and the invariants alone, with no `state` and no `view`:

"contract": { "name": "place-order", "verdict_for": ["no-duplicate-order"] }

The run's own `verdict` is then the verdict of each invariant that `verdict_for` names, and no request is judged. A history of a test that broke the invariant:

{"title":"The same order placed twice","about":{"source":"test","tool":"orders.test.ts"},"actors":[{"id":"client","name":"Shop page"},{"id":"api","name":"Orders API"}],"facts":[{"id":"orders","name":"Orders"}],"start":{"truth":{"orders":"none"}},"contract":{"name":"place-order","verdict_for":["no-duplicate-order"]},"verdict":{"is":"non_conformant","at":2,"reason":"Two orders of one intent."}}
{"by":"client","does":"place","sends":[{"id":"req1","to":"api","says":"POST /orders"}]}
{"by":"api","does":"insert without looking","receives":"req1","truth":{"orders":"two of intent 1"}}

- The header says `title`, `about`, `actors`, `facts`, `start`, `contract` and `verdict`. `verdict.is` is `conformant`, `non_conformant` or `inconclusive`, as the test found the invariants; `at` is the step that shows it, the first step line being step 1, and `reason` says why.
- A step line says who did it, `by`, what it is called, `does`, and only what it changed: `truth`, `believes`, `sends`, `receives`, `loses`.
"#
    };
}

macro_rules! evidence {
    () => {
        r#"Evidence, `contracts/<name>/evidence.json`, of mutations and of other tools' checks:

{ "records": [
  { "for": "retry-after-commit", "verdict": "conformant", "test": "orders::lost_answer_then_retry",
    "trace": "commit-lost", "commit": "3a4fe4ef", "at": "2026-12-14T09:12:40Z", "by": "cargo test" },
  { "for": "skip-key-lookup", "result": "killed", "failed": ["orders::retry_twice"], "commit": "3a4fe4ef", "by": "mutants" } ] }

- `for` is the id the record is of, or a list of ids. `verdict`: `conformant`, `non_conformant` or `inconclusive`, for a rule, an invariant or a way out; say `inconclusive` when it cannot be told, and write no record rather than guess: a target with none is unverified. The targets are the rules that `expect`, the invariants and the ways out. A rule that says `impossible` is none, and owes no record: only a checked run that meets one of its cells is one, `non_conformant`. `result`: `killed`, `survived` or `not_run`, for a mutation, with the tests that `failed`. When the tests were run without the break too, `failed` lists those that failed only with it, and `already_failing` those that failed with and without it, `[]` for none: they are no evidence of the mutation. A record with no `already_failing` is shown as "baseline not told". `diff`, of a mutation, is the change that broke the guard, as a unified diff.
- `commit` is the commit the check ran at, and `dirty: true` says it ran on changes not committed. A record is stale once a watched file changed since its commit, is not committed, or its item is not written as it was then; with no `commit`, or with `dirty`, its freshness is unknown.
- `test`, `trace` (a run of the contract by its name in `runs/`, or any trace as `show_trace` names it), `by` (the tool), `reason` and `at` (when, as RFC 3339) say where it is from. Of the records with the same `test`, `trace` and `by` for one id, the last by `at` counts; the others are kept and shown as earlier runs.
- A tool replaces its own records, those with its `by`, and leaves the others; one record a line, so that two branches' changes merge. Cox's own are the mutations' with `"by": "cox check"`: write no verdict of a run here under that name, as it is in the run's check.
"#
    };
}

/// How a contract and its evidence are written, as the agent is told
/// when it names a contract there is none of, or one that does not read.
pub const FORMAT: &str = concat!(
    folder!(),
    "\n",
    table!(),
    common!(),
    table_also!(),
    "\n",
    pattern!(),
    "\n",
    "Any contract may have a Quint model of its own, shown beside the code it stands for. Write it \
     when the pattern's model is too far from the code's words to be read beside it, or when there \
     is no pattern:\n\n",
    model!(),
    "\n",
    checks!(),
    "\n",
    evidence!(),
);

/// How a contract of properties is written: `invariants`, and a Quint
/// model tied to the code, with how a run of the code is taken in and
/// what the evidence keeps. It is the part of [`FORMAT`] that the prompt
/// `make_contract` asks for, without the table of states and the pattern,
/// so that what is said of `model` is not lost among them.
pub const MODEL_FORMAT: &str = concat!(
    folder!(),
    "\n",
    properties!(),
    common!(),
    "\n",
    "`model` in full, with the model it is of:\n\n",
    model!(),
    "\n",
    checks!(),
    "\n",
    history!(),
    "\n",
    evidence!(),
    "\n",
    "A contract may be a table of states, views and events instead, or one of the pattern \
     `idempotent-retry`: `show_contract` tells the form of those with a contract that does not \
     read.\n",
);

/// What the Contracts page, and `show_contract`, are told of one
/// contract.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Told {
    /// The project has no contract of the name: the names it has.
    Missing { name: String, names: Vec<String> },
    /// The page has it as it is: `seen` was its tag.
    Same { tag: String },
    /// Its file does not read: every problem, each with where it is.
    Invalid {
        name: String,
        /// Its file, from the project's folder.
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        evidence: Option<String>,
        tag: String,
        problems: Vec<String>,
    },
    Drawn {
        name: String,
        /// Its file, from the project's folder.
        file: String,
        /// Its evidence's file, likewise, if it has one.
        #[serde(skip_serializing_if = "Option::is_none")]
        evidence: Option<String>,
        /// What the page gives back as `seen`, to be told the contract
        /// again only once it, its evidence, the code it watches, the
        /// repository or what is kept of the Map changed.
        tag: String,
        contract: Box<Contract>,
        /// Every trace in its folder: the runs of the code, then those of
        /// its model.
        runs: Vec<crate::contracts::trace::Listed>,
        /// Its second model, one level in, if it has one.
        #[serde(skip_serializing_if = "Option::is_none")]
        inside: Option<Box<Inside>>,
    },
}

/// The second model of a contract, held to the same promises: one of its
/// actors in the parts it is made of. It is a contract of its own to all
/// that reads and checks one, and is told with the contract it is of.
#[derive(Debug, PartialEq, Serialize)]
pub struct Inside {
    /// The actor that opens onto it, by its id on the Map.
    pub of: String,
    /// As `show_contract` takes it.
    pub name: String,
    pub contract: Contract,
    /// The runs of it, as those of the contract.
    pub runs: Vec<crate::contracts::trace::Listed>,
}

/// What the Contracts page is told of the project's contracts and traces.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Contracts {
    /// The page has the list as it is: `seen` was its tag.
    Same {
        tag: String,
    },
    Listed(Listing),
}

/// The project's contracts and its single traces, for the page's list.
#[derive(Debug, PartialEq, Serialize)]
pub struct Listing {
    /// The project's name: its folder's.
    pub project: String,
    pub contracts: Vec<Listed>,
    /// The traces that no contract's page has: those of `traces`, and
    /// those of a contract's folder with no contract in it.
    pub traces: Vec<crate::contracts::trace::Listed>,
    /// What the page gives back as `seen`, to be told the list again
    /// only once a file of a contract, of evidence or of a trace changed.
    pub tag: String,
}

/// One of the project's contracts, glanced at.
#[derive(Debug, PartialEq, Serialize)]
pub struct Listed {
    /// As `show_contract` takes it: `order`, or `shop/order` for a
    /// repository's.
    pub name: String,
    /// Its file, from the project's folder.
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    #[serde(flatten)]
    pub glance: Glance,
}

/// What a list says of a contract: what its two files say alone, with
/// no Git run and nothing read of the Map, so nothing of freshness.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Glance {
    Reads {
        title: String,
        /// What needs attention, as far as its files say it: a run of the
        /// model is none of them, and what is broken is counted by run,
        /// where the page counts by fault.
        needs: Vec<Needed>,
    },
    Invalid {
        /// How many problems it has, and the first.
        problems: usize,
        first: String,
    },
}

impl Glance {
    /// With what its second model, glanced at as `inner`, needs too.
    fn with(self, inner: Self) -> Self {
        match (self, inner) {
            (Self::Reads { title, needs }, Self::Reads { needs: more, .. }) => Self::Reads {
                title,
                needs: attention::summed(&needs, &more),
            },
            (Self::Reads { .. }, invalid) | (invalid, _) => invalid,
        }
    }
}

/// Whether the project in `folder` has a contract or a trace: a look at
/// its folders' names, with no file read, for the stage's bar to ask
/// every few seconds.
#[must_use]
pub fn any(folder: &Path) -> bool {
    !named(&Project::of(folder)).is_empty() || crate::contracts::trace::any(folder)
}

/// The contracts of the project in `folder` and its single traces, each
/// glanced at: the project's own by name, then each repository's; or `Same`, with no
/// file read, when `seen` is the list's tag still, for the page to ask
/// every few seconds. No Git is run, and nothing of the Map is read.
#[must_use]
pub fn listed(folder: &Path, seen: Option<&str>) -> Contracts {
    let project = Project::of(folder);
    let mut sum = Sha256::new();
    for place in &project.places {
        stamp_all(&mut sum, place);
    }
    crate::contracts::trace::stamp_all(&project, &mut sum);
    let tag = tagged(sum);
    if seen == Some(tag.as_str()) {
        return Contracts::Same { tag };
    }
    let all = named(&project);
    let traces = crate::contracts::trace::listed(&project, |shelf| {
        let home = shelf.home();
        home.is_none_or(|home| all.iter().all(|named| named.home != home))
    });
    let contracts = all
        .iter()
        .filter(|named| !named.is_inner())
        .map(|named| Listed {
            name: named.name.clone(),
            file: project.shown(&named.path),
            evidence: named.evidence().map(|file| project.shown(&file)),
            glance: match named.inner_of(&all) {
                Some((_, inner)) => glance(&project, named).with(glance(&project, inner)),
                None => glance(&project, named),
            },
        })
        .collect();
    Contracts::Listed(Listing {
        project: project.name(),
        contracts,
        traces,
        tag,
    })
}

fn glance(project: &Project, named: &File) -> Glance {
    let Read {
        table,
        pattern,
        text,
    } = match read(project, named) {
        Ok(read) => read,
        Err(problems) => {
            return Glance::Invalid {
                problems: problems.len(),
                first: problems.into_iter().next().unwrap_or_default(),
            };
        }
    };
    let (found, _) = crate::contracts::trace::found_of(project, &named.home);
    let evidence = evidence_of(named, &table).joined(&table, found);
    let measured = Measured::Nowhere { why: String::new() };
    let contract = drawn::finish(&Drawing {
        title: table.title.as_deref().unwrap_or(&named.home.stem),
        table: &table,
        evidence: &evidence,
        measured: &measured,
        watch: &Watch::default(),
        facts: &Facts::untold("a list tells no freshness".to_owned()),
        atlas: &Atlas::bare(&named.home.within),
        root: &project.root,
        trace: &|name| Link {
            text: name.to_owned(),
            href: None,
            missing: true,
        },
        // A list shows no cell of its own.
        met: &[],
        pattern: pattern.as_ref().map(|pattern| patterned::OfPattern {
            pattern,
            written: &text,
            within: &named.home.within,
            runs: Vec::new(),
        }),
        model: model_of(named, &table, pattern.as_ref()),
        home: &named.home,
        side: &|_| Which::Code,
        alone: true,
    });
    Glance::Reads {
        title: contract.title,
        needs: attention::counted_by_kind(&contract.attention),
    }
}

/// What the model of its own that the contract `name` of the project in
/// `folder` has names that is not there, as [`told`] finds it, with the
/// contract's file from the project's folder; of its second model too, if
/// it has one. None of a contract with no model of its own, of which
/// nothing more is read, and none of one that does not read.
pub(crate) fn unpaired(folder: &Path, name: &str) -> Option<(String, Unpaired)> {
    let project = Project::of(folder);
    let own = of_model(&project, name, project.directory.as_deref())?;
    let Told::Drawn {
        file,
        contract,
        inside,
        ..
    } = told(folder, &own.name, None)
    else {
        return None;
    };
    let mut all = contract.model?.unpaired();
    if let Some(inside) = inside
        && let Some(model) = inside.contract.model
    {
        all.extend(&format!("inside `{}`: ", inside.of), model.unpaired());
    }
    Some((file, all))
}

/// The contract named `name` of the project in `folder`, read and
/// drawn, with how each record of its evidence stands against Git; or
/// `Same`, with no evidence read and no Git run, when `seen` is its tag
/// still. A chat that works in a checkout of a repository names its
/// contracts without the repository's name too. With a second model, that
/// is told in it, and the two are `Same` together alone.
#[must_use]
pub fn told(folder: &Path, name: &str, seen: Option<&str>) -> Told {
    let project = Project::of(folder);
    let all = named(&project);
    let Some(named) = project.find(&all, name, |named| &named.name) else {
        return Told::Missing {
            name: name.to_owned(),
            names: shown_names(&all),
        };
    };
    let Some((of, inner)) = named.inner_of(&all) else {
        return told_one(folder, &project, named, seen);
    };
    let (seen_outer, seen_inner) = seen.and_then(|seen| seen.split_once(BOTH)).unzip();
    let mut outer = told_one(folder, &project, named, seen_outer);
    let mut within = told_one(folder, &project, inner, seen_inner);
    match (&outer, &within) {
        (Told::Same { tag: outer }, Told::Same { tag: within }) => {
            return Told::Same {
                tag: format!("{outer}{BOTH}{within}"),
            };
        }
        (Told::Same { .. }, _) => outer = told_one(folder, &project, named, None),
        (_, Told::Same { .. }) => within = told_one(folder, &project, inner, None),
        _ => {}
    }
    outer.with(of, within)
}

impl Told {
    /// A contract with its second model, told as `within`, that the actor
    /// `of` opens onto. One whose second model does not read does not
    /// either, as half of what it says would be missing unseen.
    fn with(mut self, of: &str, within: Self) -> Self {
        let Self::Drawn {
            name: outer,
            tag,
            inside,
            ..
        } = &mut self
        else {
            return self;
        };
        match within {
            Self::Drawn {
                name,
                tag: inner,
                contract,
                runs,
                ..
            } => {
                *tag = format!("{tag}{BOTH}{inner}");
                *inside = Some(Box::new(Inside {
                    of: of.to_owned(),
                    name,
                    contract: *contract,
                    runs,
                }));
                self
            }
            Self::Invalid {
                file,
                evidence,
                tag: inner,
                problems,
                ..
            } => Self::Invalid {
                name: std::mem::take(outer),
                file,
                evidence,
                tag: format!("{tag}{BOTH}{inner}"),
                problems,
            },
            Self::Missing { .. } | Self::Same { .. } => self,
        }
    }
}

/// What is between the tags of a contract and of its second model, in the
/// tag of the two.
const BOTH: char = '~';

/// The contract `named` of `project`, in `folder`, as [`told`] tells it,
/// with nothing of a second model.
fn told_one(folder: &Path, project: &Project, named: &File, seen: Option<&str>) -> Told {
    let name = named.name.clone();
    let file = project.shown(&named.path);
    let evidence_file = named.evidence().map(|file| project.shown(&file));
    let mut sum = Sha256::new();
    stamp_home(&mut sum, &named.home, &project.places[named.place]);
    if named.before.is_some() {
        // The commands that move it name the traces that go with it.
        crate::contracts::trace::stamp_all(project, &mut sum);
    }
    let Read {
        table,
        pattern,
        text,
    } = match read(project, named) {
        Ok(read) => read,
        Err(problems) => {
            let tag = tagged(sum);
            return if seen == Some(tag.as_str()) {
                Told::Same { tag }
            } else {
                let evidence = evidence_file;
                Told::Invalid {
                    name,
                    file,
                    evidence,
                    tag,
                    problems,
                }
            };
        }
    };
    let place = &project.places[named.place];
    let atlas = Atlas::of(
        folder,
        table.map.as_deref(),
        place.repository.as_deref(),
        &named.home.within,
    );
    let measured = Measured::of(project, place, &named.path, table.repository.as_deref());
    let watch = Watch::of(&table, &measured);

    crate::contracts::trace::stamp_all(project, &mut sum);
    let mut standing = Sha256::new();
    fresh::stamp(&mut standing, &measured, &watch);
    let standing = tagged(standing);
    sum.update(&standing);
    let model = model_of(named, &table, pattern.as_ref());
    // What it rests on may be in nothing it watches.
    for ground in pattern.iter().flat_map(Pattern::grounds) {
        stamp_file(&mut sum, &named.home.within.join(&ground.file));
    }
    if let Some(model) = &model {
        // Its files in common name code too, of the actions they say.
        let (said, _) = model.said.joined(&named.home.folder(), &project.root);
        for file in said.files() {
            stamp_file(&mut sum, &named.home.within.join(file));
        }
        model.stamp(&mut sum, &named.home.folder(), &project.root);
        stamp_file(&mut sum, &vals_of(&named.home.folder()));
    }
    let tag = tagged(sum);
    if seen == Some(tag.as_str()) {
        return Told::Same { tag };
    }

    let (found, met) = crate::contracts::trace::found_of(project, &named.home);
    let evidence = evidence_of(named, &table).joined(&table, found);
    let facts = fresh::facts(&measured, &watch, &evidence.commits(), &standing);
    let traces = crate::contracts::trace::names(folder);
    let trace = |trace: &str| trace_link(&traces, &named.name, place.repository.as_deref(), trace);
    let pattern = pattern.as_ref().map(|pattern| patterned::OfPattern {
        pattern,
        written: &text,
        within: &named.home.within,
        runs: crate::contracts::trace::runs_told(project, &name),
    });
    let contract = drawn::finish(&Drawing {
        title: table.title.as_deref().unwrap_or(&named.home.stem),
        table: &table,
        evidence: &evidence,
        measured: &measured,
        watch: &watch,
        facts: &facts,
        atlas: &atlas,
        root: &project.root,
        trace: &trace,
        met: &met,
        pattern,
        model,
        home: &named.home,
        side: &|trace| crate::contracts::trace::side_of(project, trace),
        alone: false,
    });
    Told::Drawn {
        name,
        file,
        evidence: evidence_file,
        tag,
        contract: Box::new(contract),
        runs: crate::contracts::trace::listed(project, |shelf| {
            shelf.home().as_ref() == Some(&named.home)
        }),
        inside: None,
    }
}

/// The trace a record names as `trace`, of those the project has by
/// `traces`, as a link to it: a run of its `contract` by the run's name
/// alone, a trace of its repository without the repository's name, and
/// any by its name whole.
fn trace_link(traces: &[String], contract: &str, repository: Option<&str>, trace: &str) -> Link {
    let of_repository = repository.map(|repository| format!("{repository}/{trace}"));
    let found = [Some(format!("{contract}/{trace}")), of_repository]
        .into_iter()
        .flatten()
        .chain([trace.to_owned()])
        .find_map(|named| traces.iter().find(|name| **name == named));
    match found {
        Some(name) => Link {
            text: name.clone(),
            href: Some(crate::contracts::trace::href(name)),
            missing: false,
        },
        None => Link {
            text: trace.to_owned(),
            href: None,
            missing: true,
        },
    }
}

/// Adds the size and time of `file` as it is now to `sum`, or that
/// there is none.
fn stamp_file(sum: &mut Sha256, file: &Path) {
    let stat = std::fs::metadata(file).ok().map(|stat| {
        let changed = stat
            .modified()
            .ok()
            .and_then(|changed| changed.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |changed| changed.as_nanos());
        (stat.len(), changed)
    });
    sum.update(format!("{}\0{stat:?}\0", file.display()));
}

/// A contract of the project, before it is read.
struct File {
    /// As `show_contract` takes it.
    name: String,
    home: Home,
    /// Its file: in its folder, or where it was before it had one.
    path: PathBuf,
    /// The file of its name beside the contracts' folders, where one was
    /// before each had its own, if it is still there: it is not read.
    before: Option<PathBuf>,
    /// Which of the project's places it is of.
    place: usize,
    /// Of a contract an AEL repository declares: what it is written as,
    /// or why it is not.
    declared: Option<Result<Written, Vec<String>>>,
}

impl File {
    /// Whether it is the second model of another.
    fn is_inner(&self) -> bool {
        matches!(&self.declared, Some(Ok(written)) if written.inner)
    }

    /// Its second model, of `all`, with the actor that opens onto it.
    fn inner_of<'f>(&'f self, all: &'f [Self]) -> Option<(&'f str, &'f Self)> {
        let of = self.declared.as_ref()?.as_ref().ok()?.inside.as_deref()?;
        let name = format!("{}{}", self.name, crate::map::ael::INSIDE);
        Some((of, all.iter().find(|file| file.name == name)?))
    }

    /// The hash of its text as it is now, which a check of a trace keeps
    /// to tell whether it was judged by this text; none of one that is
    /// not there, or is not written.
    fn sha256(&self) -> Option<String> {
        match &self.declared {
            Some(written) => {
                let written = written.as_ref().ok()?;
                Some(crate::contracts::trace::sha256(written.text.as_bytes()))
            }
            None => Some(crate::contracts::trace::sha256(
                &std::fs::read(&self.path).ok()?,
            )),
        }
    }

    /// Its evidence's file, if there is one.
    fn evidence(&self) -> Option<PathBuf> {
        Some(self.home.evidence()).filter(|file| file.is_file())
    }

    /// Why it is not read, if a file of it is where contracts were before
    /// each had a folder: with the commands that move it and its runs.
    fn misplaced(&self, project: &Project) -> Option<String> {
        let Some(before) = &self.before else {
            let evidence = self.evidence_before()?;
            let shown = |file: &Path| quoted(&project.shown(file));
            let (from, to) = (shown(&evidence), shown(&self.home.evidence()));
            return Some(if self.evidence().is_some() {
                format!(
                    "{from} is where the contract's evidence was before, and only {to} is read: \
                     take what is newer of the two into that one, and delete {from}"
                )
            } else {
                format!(
                    "its evidence is read from its folder, and {from} is where it was before. To \
                     move it, run in the project's folder:\nmv -n {from} {to}"
                )
            });
        };
        let shown = project.shown(before);
        if self.home.contract().is_file() {
            return Some(format!(
                "{shown} is beside the folder of the contract of its name, and only {} is read: \
                 take what is newer of the two into that one, and delete {shown}",
                project.shown(&self.home.contract())
            ));
        }
        Some(format!(
            "a contract is read from a folder of its own, and {shown} is where one was before. \
             To move it and its runs, run in the project's folder:\n{}",
            self.moves(project).join("\n")
        ))
    }

    /// The commands that bring what is of the contract into its folder,
    /// and check it there.
    fn moves(&self, project: &Project) -> Vec<String> {
        let shown = |file: &Path| quoted(&project.shown(file));
        let mut commands = Vec::new();
        if let Some(before) = &self.before {
            commands.push(format!("mkdir -p {}", shown(&self.home.folder())));
            commands.push(format!(
                "mv -n {} {}",
                shown(before),
                shown(&self.home.contract())
            ));
            if let Some(evidence) = self.evidence_before() {
                commands.push(format!(
                    "mv -n {} {}",
                    shown(&evidence),
                    shown(&self.home.evidence())
                ));
            }
        }
        let runs = crate::contracts::trace::moves(project, &self.home);
        let moved = runs.iter().any(|command| command.starts_with("mv "));
        commands.extend(runs);
        if moved || !crate::contracts::trace::names_in(project, &self.home.runs()).is_empty() {
            commands.push(self.checks(project));
        }
        commands
    }

    /// The command that checks it, run in the project's folder: of a
    /// worktree's, there, as the name is else the one's of the
    /// repository's own checkout.
    fn checks(&self, project: &Project) -> String {
        let place = &project.places[self.place];
        if place.repository.is_some() && place.repository == project.directory {
            let folder = quoted(&project.shown(&place.within));
            return format!("(cd {folder} && cox --check {})", quoted(&self.home.stem));
        }
        format!("cox --check {}", quoted(&self.name))
    }

    /// The file its evidence was before it had a folder, if it is there.
    fn evidence_before(&self) -> Option<PathBuf> {
        let name = format!("{}{EVIDENCE_BEFORE}", self.home.stem);
        Some(self.home.folder().with_file_name(name)).filter(|file| file.is_file())
    }
}

/// The names of the contracts of `project`, as `show_contract` takes
/// them.
pub(crate) fn names(project: &Project) -> Vec<String> {
    shown_names(&named(project))
}

/// The names of `all` as the human is told them: a second model is told
/// with the contract it is of.
fn shown_names(all: &[File]) -> Vec<String> {
    let shown = all.iter().filter(|file| !file.is_inner());
    shown.map(|file| file.name.clone()).collect()
}

/// The commands that bring the single traces that are runs of the
/// contract of `home` alone into its folder, and check them there; with
/// the contract, while it is where contracts were before.
pub(crate) fn moves(project: &Project, home: &Home) -> Vec<String> {
    let all = named(project);
    let file = all.iter().find(|file| file.home == *home);
    file.map_or_else(Vec::new, |file| file.moves(project))
}

/// The project's contracts: its own by name, then each repository's,
/// named after the repository too.
fn named(project: &Project) -> Vec<File> {
    let mut all = Vec::new();
    for (index, place) in project.places.iter().enumerate() {
        let folder = place.within.join(CONTRACTS);
        let files = stats(&folder);
        let before: BTreeSet<&str> = files.keys().filter_map(|file| stem_before(file)).collect();
        let home = |stem: &str| Home::kept(&place.within, stem);
        let mut stems: BTreeSet<String> = shelf::homes(&place.within)
            .into_iter()
            .filter(|stem| home(stem).contract().is_file())
            .collect();
        stems.extend(before.iter().map(|stem| (*stem).to_owned()));
        let declared = declared_in(place, index, &stems);
        for stem in stems {
            let home = home(&stem);
            let before =
                (before.contains(stem.as_str())).then(|| folder.join(format!("{stem}.json")));
            let own = home.contract();
            all.push(File {
                name: place.name(&stem),
                path: match &before {
                    Some(before) if !own.is_file() => before.clone(),
                    _ => own,
                },
                home,
                before,
                place: index,
                declared: None,
            });
        }
        all.extend(declared);
    }
    all
}

/// The contracts the `.ael/` of `place` declares, if it has one: each by
/// its `QuintContract`'s id, with the folder of its specification as its
/// own. A repository whose `.ael/` does not read has one, named after
/// the folder, that tells why, and so does one whose id is that of one
/// of `kept`, those in the repository's `contracts`, which is the one
/// its name is asked of.
fn declared_in(place: &Kept, index: usize, kept: &BTreeSet<String>) -> Vec<File> {
    if !place.ael.is_backed() {
        return Vec::new();
    }
    let file = |stem: &str, folder: &str, declared| File {
        name: place.name(stem),
        home: Home {
            within: place.within.clone(),
            stem: stem.to_owned(),
            by: shelf::By::Ael {
                spec: place.ael.spec().to_owned(),
                folder: folder.to_owned(),
            },
        },
        path: place.ael.spec().join(crate::map::ael::AEL),
        before: None,
        place: index,
        declared: Some(declared),
    };
    let read = place.ael.read();
    if let Err(problems) = &read.bundle {
        return vec![file(
            crate::map::ael::MAP,
            crate::map::ael::AEL,
            Err(problems.clone()),
        )];
    }
    let contracts = read.contracts().iter().map(|written| match written {
        Ok(written) if kept.contains(&written.id) => {
            let why = format!(
                "the QuintContract `{id}` has the id of the contract in `{CONTRACTS}/{id}`, \
                 which is the one read by that name: give one of the two another",
                id = written.id
            );
            file(&written.id, crate::map::ael::AEL, Err(vec![why]))
        }
        Ok(written) => file(&written.id, &written.folder, Ok(written.clone())),
        Err((id, problems)) => file(id, crate::map::ael::AEL, Err(problems.clone())),
    });
    contracts.collect()
}

/// The contract a file named `file` beside the contracts' folders was,
/// before each had its own; none for one of evidence, and for what is no
/// JSON.
fn stem_before(file: &str) -> Option<&str> {
    if file.ends_with(EVIDENCE_BEFORE) {
        return None;
    }
    file.strip_suffix(".json").filter(|stem| !stem.is_empty())
}

/// Adds the files of the contracts of `place` as they are now to `sum`,
/// but for their runs.
pub(crate) fn stamp_all(sum: &mut Sha256, place: &Kept) {
    let within = &place.within;
    stamp(sum, &within.join(CONTRACTS), |_| true);
    for stem in shelf::homes(within) {
        stamp(sum, &within.join(CONTRACTS).join(stem), |_| true);
    }
    if place.ael.is_backed() {
        sum.update(place.ael.stamp());
        for (_, folder) in place.ael.homes() {
            stamp(sum, &place.ael.spec().join(folder), |_| true);
        }
    }
}

/// Adds the files of the contract of `home`, one of `place`, to `sum`,
/// and the one beside it that is not read.
fn stamp_home(sum: &mut Sha256, home: &Home, place: &Kept) {
    if matches!(home.by, shelf::By::Ael { .. }) {
        sum.update(place.ael.stamp());
    }
    stamp(sum, &home.folder(), |_| true);
    stamp(sum, &home.within.join(CONTRACTS), |file| {
        file.strip_suffix(EVIDENCE_BEFORE) == Some(&home.stem)
            || stem_before(file) == Some(&home.stem)
    });
}

/// A contract's file, read.
struct Read {
    text: String,
    table: table::Table,
    /// The pattern it names, whose table that is.
    pattern: Option<Pattern>,
}

/// Reads `named`, with every problem when it does not read: those of its
/// text, and that of a `repository` it may not name.
fn read(project: &Project, named: &File) -> Result<Read, Vec<String>> {
    let text = text_of(project, named)?;
    let table = read_text(project, named, &text)?;
    let pattern = Pattern::of(&text).transpose()?;
    Ok(Read {
        text,
        table,
        pattern,
    })
}

/// The ids of the invariants of the contract `text` says, as a
/// `contract.json` does.
///
/// # Errors
///
/// Every problem of it.
#[cfg(test)]
pub(crate) fn read_declared(text: &str) -> Result<Vec<String>, Vec<String>> {
    let table = table::read(text)?;
    let invariants = table.invariants.into_iter();
    Ok(invariants.map(|invariant| invariant.id).collect())
}

/// The model of the contract `named`: its own, and else its pattern's.
fn model_of(
    named: &File,
    table: &table::Table,
    pattern: Option<&Pattern>,
) -> Option<ModelDeclared> {
    let notes = match &named.declared {
        Some(Ok(written)) => written.notes.as_slice(),
        _ => &[],
    };
    let own = table.model.clone().map(|said| ModelDeclared {
        said,
        library: Vec::new(),
        told: notes.to_vec(),
        words: words_of(named).cloned(),
    });
    own.or_else(|| pattern.map(Pattern::modelled))
}

/// What the Map calls the parts of the contract `named`, of one whose
/// specification is to call their modules so.
fn words_of(named: &File) -> Option<&ModelWords> {
    match &named.declared {
        Some(Ok(written)) => written.words.as_ref(),
        _ => None,
    }
}

/// The text of `named`: what `.ael/` declares, written, or else what is
/// read from its folder alone.
fn text_of(project: &Project, named: &File) -> Result<String, Vec<String>> {
    match &named.declared {
        Some(Ok(written)) => return Ok(written.text.clone()),
        Some(Err(problems)) => return Err(problems.clone()),
        None => {}
    }
    if let Some(why) = named.misplaced(project) {
        return Err(vec![why]);
    }
    std::fs::read_to_string(&named.path).map_err(|error| vec![format!("{CONTRACT}: {error}")])
}

/// The table of the text `named` has.
fn read_text(project: &Project, named: &File, text: &str) -> Result<table::Table, Vec<String>> {
    let table = table::read(text)?;
    let place: &Kept = &project.places[named.place];
    let repositories = || -> Vec<&str> {
        project
            .places
            .iter()
            .filter_map(|place| place.repository.as_deref())
            .collect()
    };
    match (&table.repository, &place.repository) {
        (Some(_), Some(own)) => Err(vec![format!(
            "repository: a contract of the repository `{own}` is measured in it: leave \
             `repository` out"
        )]),
        // A copy of a repository without its `.git` is read too: what
        // the contract says holds, and only its freshness is not known.
        (Some(named), None)
            if !repositories().contains(&named.as_str()) && !is_plain(project, named) =>
        {
            Err(vec![format!(
                "repository: the project has no repository `{named}`: it has {}",
                match repositories().as_slice() {
                    [] => "none".to_owned(),
                    all => all.join(", "),
                }
            )])
        }
        _ => Ok(table),
    }
}

/// Whether the project has a directory `named` that is no repository.
fn is_plain(project: &Project, named: &str) -> bool {
    let mut parts = Path::new(named).components();
    // One with a `.git` goes by another name, as `Shop` for `shop` where
    // the disk takes both.
    let one = matches!((parts.next(), parts.next()), (Some(Component::Normal(one)), None) if one == named);
    let folder = project.root.join(DIRECTORIES).join(named);
    one && folder.is_dir() && !folder.join(".git").exists()
}

/// The evidence file of `named`, of the contract `table`.
fn evidence_of(named: &File, table: &table::Table) -> Evidence {
    let Some(file) = named.evidence() else {
        return Evidence::Absent;
    };
    match std::fs::read_to_string(file) {
        Ok(text) => evidence::read(&text, table),
        Err(error) => Evidence::Unreadable {
            problems: vec![error.to_string()],
        },
    }
}
