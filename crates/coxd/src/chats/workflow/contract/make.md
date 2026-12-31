Make a contract of this project with me. Its name: {name}. What it is to promise: {about}.

A contract verifies what must stay true across a system's externally observable boundaries — regardless of request order, retries, or faults — and checks the real system (or proposed design) against those promises with Quint and TLC. It is shown beside the Map on the stage. How each key of its files is written is at the end of this message.

## Core principles (apply at every step)

1. **Separate what is verified from how the implementation works (4-layer architecture).**
   - **Layer 1 — Shared boundaries & outside actors (`contracts/shared/`):** outside systems/devices, communication boundaries, and boundary faults. Reuse existing files via `model.shared` and `import ... from "../shared/..."` instead of duplicating them. A `person` actor has **no** communication boundary, **no** `module`, and **no** `states` — only `id`, `name`, `role: "person"`, `map`, `observes`, and `note`.
   - **Layer 2 — What is verified (`*Contract` module, e.g. `order_contract.qnt`):** promises expressed **solely as `pure def`s** over externally observable facts and outputs (device screens, emitted paper, explicit user/operator alerts, external API outcomes). Never `import` an `*Impl` module, and never mention internal DB tables, caches, TTLs, queues, or helper flags.
   - **Layer 3 — Real implementation model (`*Impl` below: the modules of e.g. `order_impl.qnt`, one for each actor, each called by the Map's name for it as principle 6 says):** how the real code (or proposed design) actually works — its states, rules, constraints, trade-offs, and internal crashes/restarts. Contains **no** properties (`val`/`temporal`) and **no** `scenes`.
   - **Layer 4 — Verification harness (`Verify*` module = `model.main`, e.g. `verify.qnt`):** a **single, thin `main` module** (target ~150–300 lines, minimal ghost/helper variables) that wires Layer 1 (outside actors, boundaries, faults) and Layer 3 (`*Impl`), and binds Layer 2 (`*Contract`) `pure def`s as `val` (safety) and `temporal` (liveness with `weakFair`) for TLC (`"checker": "tlc"`).

2. **Cut contracts end-to-end to the terminal external boundary, never by internal module.**
   - Start from the relevant Map driver (`top.drivers`) and follow the promise all the way to every external boundary where a person or the outside world observes the outcome.
   - Do **not** split a downstream external boundary into a separate contract just because the codebase separates internal modules (for example, an ordering or checkout contract must include the receipt/kitchen printer boundary if orders produce slips on paper, rather than stopping at an internal queue).

3. **One `main` module equal to the real system. No fake `GoodDay` scenes, no mutation scenes.**
   - `main` must always model the real system (or target design) **as it actually is**, including real faults and real trade-offs. Never invent a sanitized `GoodDay`, `Calm`, or `HappyDay` module to make `main` pass.
   - **Omit `scenes` by default** (leave `model.scenes` absent or empty). Do not copy-paste the system module per property or per fault. Do not add fault-free scenes to prove non-vacuity — use `reaches` instead.
   - **Never put guard-removal mutation tests (`NoHashCheck`, `NoResetGuard`, `SlipNoRecover`, `NoResend`, etc.) in `scenes`.** Cox counts any breaking scene as a contract violation (`Broken`) on the Map. To prove a guard in `*Impl` actually matters, use Cox's built-in **switch** mechanism: declare `const GUARD: bool` inside `*Impl`, write `GUARD implies X` as a standalone top-level clause in the action, and instantiate with `import Shop(GUARD = true) as Shop` in `main` (do not rename with a short alias on parameterized imports). **Keep state space finite when `GUARD = false`:** every counter, retry count, or growing set inside a guarded action must have an explicit bound independent of `GUARD` (e.g. `sends < MAX_SENDS`), or TLC will diverge when Cox turns the switch off.
   - Add `scenes` only if I explicitly ask to compare design alternatives or isolate a second hidden counterexample after seeing `main`.

4. **Stay faithful to the real code, keep promises frozen after agreement, and report counterexamples neutrally.**
   - When writing `*Impl`, record what the code *does*, not what it *should* do. Cite file paths and lines for boundary properties (`evidence.refs`) and faults (`refs`).
   - **Do not silently add, remove, or weaken agreed promises** during Steps 3–4. If reading the code reveals another promise worth checking, finish verifying the agreed set as-is and propose the extra promise at the end of Step 5.
   - Do not automatically label every counterexample a "bug": check comments and design constraints first. A counterexample means the real implementation does not satisfy the stated promise; present the code's stated intent alongside the three choices: (a) change the implementation, (b) narrow/revise the promise in `*Contract`, or (c) leave it as a known open gap.

5. **Keep `observes` unique and direct; avoid Quint 0.35 variable-name collisions across boundaries.**
   - List each externally observed quantity in `observes` **exactly once** across all actors, placed on the observing `person` or `outside` actor, pointing directly to the source `Module::varOrVal` (e.g. `Shop::screenBadge`, `Handy::wishes`, `KitchenPrinter::paper`). Do not create copy `val`s in `Verify*` just to mirror it, and do not register the same observation `name` or variable on both `person` and `system`.
   - In Quint 0.35, importing two boundary modules that declare the same `var` name (e.g. both declare `outbound` / `inbound`) into one `Verify*` module fails with a "variable updated twice" error. Furthermore, merging multiple shared JSON files that share `actions` key names (e.g. `dropOutbound`, `dropInbound`, `receiveAnswer`) silently overwrites one boundary's action metadata. When creating new shared boundary files, prefix **both** variable names and JSON `actions` keys by boundary name (e.g. `printerOutbound`, `printerDropOutbound`). When existing read-only shared boundaries collide, replace the colliding boundary locally with prefixed variable and action names inside `contracts/<name>/`, override its boundary/actions entries in `contract.json`, and note the shared-cleanup candidate in Step 5.

6. **Bring no word to the model that the Map does not have.**
   - Call the Quint module of each actor and each boundary by the id the Map has for it, in PascalCase: the node `kitchen_printer` is `module KitchenPrinter`, the interface `handy_api` is `HandyApi`. A module of one component inside an actor goes by the id of that component's node. Never coin a name for the contract, such as `PrinterDevice`, `OrderImpl` or `HandyWire`: a run shows these names beside the Map.
   - One module is one actor or one boundary. Do not keep the state of two boxes of the Map in one module, and call every module with a `var`, except `main`, by one of these names. A shared module takes its name as it is imported: `import Wire(NAME = "handy") as HandyApi`.
   - Where the repository has `.cox/kcl.mod`, a check refuses other names. Elsewhere, keep to the same rule for new modules, and leave those of existing contracts as they are. When the Map has no node for an actor, say so and settle its name on the Map first.

## Workflow

Follow these steps in order. **Do not read or model internal implementation logic before proposing the external promises in Step 2.**

1. **Survey the Map and external boundaries.**
   - Call `show_map` and read the drivers (`top.drivers`), the central box, and every downstream outside node that receives outcomes of the area in scope.
   - Check `contracts/shared/` to see which shared boundary definitions and Quint modules already exist. Do **not** read or copy non-shared `contracts/*/` folders.
   - Read only boundary interfaces and entrypoints as needed to confirm the three boundary axes (`direction`, `sync`, `irreversible`) and plausible boundary faults, with `refs`.

2. **Propose what is verified FIRST (implementation-blind), then pause for agreement.**
   - Present concisely, without naming internal implementation variables, caches, TTLs, or `scenes`:
     - **Scope:** the driver, central system box, and **all** terminal external boundaries included (and anything explicitly excluded).
     - **Actors, external operations, and boundary faults** (noting which shared files in `contracts/shared/` will be reused or created; never attach a boundary, `module`, or `states` to a `person` actor).
     - **Promises (`*Contract` `pure def`s):** a focused set of **3–5 promises** (2–4 safety + 1–2 liveness `temporal`). For **every** promise, show in a compact table or bullet list: (a) the plain statement in the conversation language, (b) the external observation(s) it reads and which `outside`/`person` actor or boundary produces each (if a promise needs an internal table, rewrite it in observable terms or name an explicit external view `val`), and (c) a one-line `pure def` signature sketch.
   - End with one question asking me to agree on the scope and promises before you inspect internal implementation logic or write any file.

3. **Model the real implementation (`*Impl`).**
   - After I agree, read the real code of the area thoroughly (every writer, rule, timer/expiry, persistence boundary, crash/restart path, and comment explaining intentional trade-offs).
   - Write the 4-layer Quint files under `contracts/<name>/`:
     - Reuse `contracts/shared/*.qnt` for Layer 1 (working around any Quint 0.35 variable-name collision locally with prefixed names if shared files are read-only).
     - Write Layer 2 (`*Contract`, pure `pure def`s only — no `var`, no `*Impl` import).
     - Write Layer 3 (`*Impl`, real behavior, no `val`/`temporal` properties, no `scenes`). Declare lifecycle states as sum types (`type S = A | B | C`) so Cox extracts FSMs. Use `const GUARD: bool` + standalone `GUARD implies X` for critical guards so Cox runs switch-off sanity checks without fake scenes.
   - Place a plain-language `//` comment directly above **every** `action` definition (in `*Impl` and `Verify*`).
   - **Budget state space early (including switch-OFF runs and liveness):** start with small finite bounds (`MAX_*`, e.g. 1–2 operations and 1 fault budget when combining multiple boundaries), put explicit `MAX_*` caps on every counter/retry/set even when a switch `GUARD` is `false` (e.g. `sends < MAX_SENDS`), and group liveness fairness into **1–2 aggregate actions** (e.g. `action progress = any { ... }; weakFair(progress, vars)`) rather than chaining 4+ separate `weakFair(a_i, vars)` conjuncts. Run TLC early to measure distinct states and wall time (target a few thousand to tens of thousands of states, comfortably under ~60 s), and widen bounds only if runtime stays fast.

4. **Wire `Verify*` (`main`), write `contract.json`, run TLC, and validate.**
   - Write Layer 4 (`Verify*`, the single thin `main` module, target ~150–300 lines, minimal ghost variables) wiring Layer 1 + Layer 3 (using `import Shop(GUARD = true) as Shop` when switches exist), attaching the agreed Layer 2 `pure def`s as `val` and `temporal` (with `weakFair`), and defining `reaches` `val`s.
   - Write `contracts/<name>/contract.json` using the v17 schema (`checker: "tlc"`, `shared`, `actors`, `boundaries`, `actions`, `properties`, `reaches`; omit `scenes`; no legacy `protocol`/`correlation`/`handled_by`). Keep `person` actors strictly to `{id, name, role, map, observes?, note?}` (no `module`, no `states`). Keep `observes` unique and directly pointing to source `Module::varOrVal`. Set `kind` on each state in `states`, omit helper counters from `states`, and keep `evidence` (`direction`, `sync`, `irreversible` with `refs`) complete on every boundary.
   - For any computed `val` listed in `observes`, ensure a property or `reaches` references it and write it as a multi-line body (e.g. local `val x = ...; x`) so TLC emits it into `model/vals.jsonl`.
   - Run `check_contract` with `contract: "<name>"` and `model: true`, then call `show_contract` with `contract: "<name>"`.
   - Fix any schema problem, unreached `reaches` state, unused-switch warning, or missing/duplicate `observes` value before reporting.

5. **Report results and trade-offs.**
   - Summarize:
     - Files created (and shared boundaries reused, plus any shared-boundary cleanup needed for variable-name collisions).
     - For each agreed property in `main`: held (distinct states) or broken (step count, ending kind, plain-language trace of what happened).
     - Switch sanity results (`Switches off`) and `reaches` status.
     - For each broken property: what the real code actually does (with `file:line` and comments on intent/constraints), plus the three options: (a) change the implementation, (b) revise the promise in `*Contract`, or (c) leave it open as a known limitation.
     - Optionally, any extra promises discovered while reading the code that were **not** part of the agreed set, offered as follow-up candidates.
   - Write `title`, `about`, `says`, `note`, action `label`, fault descriptions, `evidence` explanations, `//` comments above actions, and your replies in the language we talk in.
