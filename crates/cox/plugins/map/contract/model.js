// A contract of a pattern or a model, as coxd told it, with what the page
// looks up in it: the pairs of its model and the code, the links of each,
// the properties with their scenarios, and the objects of the model, each
// laid out as the page draws it. Nothing of it is judged here, and no
// place in a file is worked out: each is where coxd says.

const EMPTY = { files: [], properties: [], pairs: [], assumptions: [], observed: [], sources: [], problems: [], types: [], objects: [], actions: [], defs: [], stores: [], outside: [], unverified: [], contrasts: [], switches: [], actors: [], boundaries: [], lanes: {} };
const HUES = 5;

// What an operation does to its object, as the page calls it when the
// contract gives no word of its own.
const ROLES = {
  create: { label: "Create", tone: "ok" },
  update: { label: "Change", tone: "info" },
  remove: { label: "Remove", tone: "bad" },
  other: { label: "Other", tone: "none" },
};
const roleOf = (op) => ({ ...(ROLES[op.role] ?? ROLES.other), ...(op.label ? { label: op.label } : {}) });

/// How a link stands: the code has it, has it otherwise, or has it not.
export const standOf = (link) => (link.gap ? "bad" : link.note || link.gap_id || link.role === "unguarded" || !link.code.length ? "part" : "ok");

const named = (all) => new Map(all.map((one) => [one.name, one]));
const onLines = (link, { file, line, until = line }) => link.quint.some((token) => token.file === file && token.line >= line && token.line <= until);

// An object as it is drawn: the links of its structure, its operations
// by what they do, each clause with the links on its lines, what the code
// does to it that the model has not, and what reads it. Every part that
// can be gone to has a `spot`.
function laidOut(model, object, pairs, actions, defs) {
  const pairOf = (id) => pairs.find((pair) => pair.id === id) ?? null;
  const own = pairOf(object.pair);
  const roled = own?.links.some((link) => link.role);
  const isStructure = (link) => !roled || link.role === "structure" || link.role === "stored";
  const groups = [];
  const group = ({ label, tone }) => groups.find((one) => one.label === label) ?? groups[groups.push({ label, tone, rows: [] }) - 1];
  for (const op of object.operations) {
    const action = actions.get(op.action);
    if (!action) continue;
    const pair = pairOf(action.pair);
    const all = pair?.links ?? [];
    const withLinks = (clause) => ({ clause, links: all.filter((link) => onLines(link, clause)) });
    const entries = (action.entries ?? []).map((entry) => ({ name: entry.name, clauses: entry.clauses.map(withLinks) }));
    const every = [...action.clauses, ...(action.entries ?? []).flatMap((entry) => entry.clauses)];
    const clauses = action.clauses.filter((clause) => op.primary || (clause.kind === "post" && (clause.objects ?? []).includes(object.name))).map(withLinks);
    const loose = op.primary ? all.filter((link) => !every.some((clause) => onLines(link, clause))) : [];
    const role = roleOf(op);
    group(role).rows.push({
      kind: "op",
      spot: `op:${object.name}:${action.name}`,
      op,
      action,
      pair,
      role,
      clauses,
      entries: op.primary ? entries : [],
      loose,
      links: [...new Set([...clauses, ...(op.primary ? entries.flatMap((entry) => entry.clauses) : [])].flatMap((one) => one.links).concat(loose))],
    });
  }
  const outside = model.outside.filter((one) => one.object === object.name);
  for (const out of outside.filter((one) => one.kind === "entry")) {
    const like = groups.flatMap((one) => one.rows).find((row) => row.kind === "op" && row.action.name === out.like);
    const role = like?.role ?? { label: out.role ?? ROLES.other.label, tone: "none" };
    group(role).rows.push({ kind: "entry", spot: `out:${out.id}`, out, role });
  }
  return {
    ...object,
    spot: `obj:${object.name}`,
    pair: own,
    structure: own ? own.links.filter(isStructure) : [],
    rest: own ? own.links.filter((link) => !isStructure(link)) : [],
    groups,
    outside: outside.filter((one) => one.kind !== "entry").map((out) => ({ out, spot: `out:${out.id}` })),
    contrasts: model.contrasts.map((contrast, n) => ({ contrast, spot: `contrast:${n}` })).filter(({ contrast }) => contrast.object === object.name),
    refs: object.references.map((name) => defs.get(name)).filter(Boolean).map((def) => ({ def, pair: pairOf(def.pair), spot: `def:${object.name}:${def.name}` })),
  };
}

// Where each gap, and each pair, is among the objects: the spot of what
// carries it, a link before an entry before a contrast.
function placed(objects) {
  const gaps = new Map();
  const homes = new Map();
  const objectOf = new Map();
  const put = (into, key, spot) => key && !into.has(key) && into.set(key, spot);
  const rows = (object) => object.groups.flatMap((group) => group.rows);
  for (const object of objects) {
    put(homes, object.pair?.id, object.spot);
    objectOf.set(object.spot, object.name);
    for (const row of rows(object)) {
      objectOf.set(row.spot, object.name);
      if (row.kind === "op" && row.op.primary) put(homes, row.pair?.id, row.spot);
    }
    for (const one of [...object.outside, ...object.contrasts, ...object.refs]) objectOf.set(one.spot, object.name);
    for (const ref of object.refs) put(homes, ref.pair?.id, ref.spot);
    const links = [...object.structure, ...object.rest, ...rows(object).flatMap((row) => row.links ?? []), ...object.refs.flatMap((ref) => ref.pair?.links ?? [])];
    for (const link of links) objectOf.set(`link:${link.key}`, object.name);
  }
  const all = (pick) => objects.flatMap(pick);
  for (const link of all((object) => [...object.structure, ...object.rest, ...rows(object).flatMap((row) => row.links ?? []), ...object.refs.flatMap((ref) => ref.pair?.links ?? [])])) put(gaps, link.gap_id, `link:${link.key}`);
  for (const one of all((object) => [...rows(object).filter((row) => row.kind === "entry"), ...object.outside])) put(gaps, one.out.gap_id, one.spot);
  for (const one of all((object) => object.contrasts)) put(gaps, one.contrast.gap_id, one.spot);
  return { gaps, homes, objectOf };
}

// A property as the pattern and the model tell it, one under the other.
/// A property as the page reads it: what the pattern says of it, `one`,
/// with what the model tells of it, `modelled`, either of which may be
/// none.
export const merged = (one, modelled) => ({ ...modelled, ...one, expr: modelled?.expr ?? [], val: modelled?.val, found: modelled?.found, scenes: modelled?.scenes ?? [], terms: modelled?.terms ?? [], bindings: modelled?.bindings ?? [], switched: modelled?.switches ?? [], scenarios: one?.scenarios ?? [], status: one?.status ?? modelled.status });

/// What `json`, a contract drawn, tells, or nothing when it is told by
/// neither a pattern nor a model. One with a second model has it as
/// `inside`, read as this one and by the same name, with the box that
/// `opens` onto it.
export function read(json) {
  const x = readOne(json);
  const { inside } = json;
  return x && inside ? { ...x, inside: { ...readOne({ ...json, contract: inside.contract, runs: inside.runs }), opens: inside.of } } : x;
}

/// The model of `x` to show where the map has the boxes open that `opened`
/// says are: the second one, where the box that opens onto it is.
export const shownAt = (x, opened) => (x?.inside && opened(x.inside.opens) ? x.inside : x);

function readOne(json) {
  const { contract, name, file } = json;
  const { pattern = null } = contract;
  if (!pattern && !contract.model) return null;
  const model = { ...EMPTY, ...contract.model };
  const said = pattern?.properties ?? [];
  const properties = [
    ...said.map((one) => merged(one, model.properties.find(({ id }) => id === one.id))),
    ...model.properties.filter(({ id }) => !said.some((one) => one.id === id)).map((one) => merged(null, one)),
  ];
  const pairs = [...model.pairs, ...model.assumptions];
  let keys = 0;
  const links = pairs.flatMap((pair) => {
    pair.links = pair.links.map((link) => ({ ...link, key: String(++keys), hue: `k${((link.n - 1) % HUES) + 1}`, pair }));
    return pair.links;
  });
  const types = named(model.types);
  const actions = named(model.actions);
  const defs = named(model.defs);
  const objects = model.objects.map((object) => laidOut(model, object, pairs, actions, defs));
  const settings = (pattern?.world ?? []).flatMap((group) => group.switches.map((one) => ({ ...one, group: group.name })));
  return {
    json,
    name,
    file,
    title: contract.title,
    contract,
    pattern,
    modelled: Boolean(contract.model),
    model,
    properties,
    pairs,
    links,
    types,
    actions,
    defs,
    objects,
    stores: new Map(model.stores.map((one) => [one.id, one])),
    ...placed(objects),
    settings,
    tabled: (contract.matrix?.events.length ?? 0) > 0,
    mutations: contract.mutations ?? [],
  };
}

export const pairOf = (x, id) => x.pairs.find((pair) => pair.id === id);
export const pairOfSymbol = (x, symbol) => x.pairs.find((pair) => pair.symbols.includes(symbol));
export const linkOf = (x, key) => x.links.find((link) => link.key === key);
export const typeOf = (x, name) => x.types.get(name) ?? null;
export const objectOf = (x, name) => x.objects.find((one) => one.name === name) ?? null;
export const actionOf = (x, name) => x.actions.get(name) ?? null;
export const defOf = (x, name) => x.defs.get(name) ?? null;
export const storeOf = (x, id) => x.stores.get(id) ?? null;
/// The spot of what carries the gap `id` among the objects.
export const gapOf = (x, id) => x.gaps.get(id) ?? null;
/// The spot `pair` is told at among the objects, if it is.
export const homeOf = (x, pair) => x.homes.get(pair.id) ?? null;
/// The tab the row of `pair` is in.
export const tabOf = (pair) => (pair.group === "assumption" ? "env" : "model");

/// The object a name of the model is about: the one a variable or a field
/// is of, the first a definition reads, the one an operation is first of.
export function objectAbout(x, { kind, name, is, of }) {
  const first = (names = []) => names.map((one) => objectOf(x, one)).find(Boolean) ?? null;
  if (kind === "var" || kind === "field") return first([of, is]);
  if (kind === "type") return objectOf(x, name) ?? x.objects.find((object) => typeOf(x, object.name)?.fields?.some((field) => (field.names ?? []).includes(name))) ?? null;
  if (kind === "variant") return objectAbout(x, { kind: "type", name: [...x.types.values()].find((type) => (type.variants ?? []).includes(name))?.name });
  if (kind === "action") return x.objects.find((object) => object.operations.some((op) => op.action === name && op.primary)) ?? x.objects.find((object) => object.operations.some((op) => op.action === name)) ?? null;
  return objectOf(x, name) ?? first(defOf(x, name)?.objects) ?? x.objects.find((object) => object.references.includes(name)) ?? null;
}
/// The spot a name of the model is told at among the objects, if it is.
export function spotAbout(x, about) {
  const object = objectAbout(x, about);
  if (!object) return null;
  const spot = about.kind === "action" ? `op:${object.name}:${about.name}` : `def:${object.name}:${about.name}`;
  return x.objectOf.has(spot) ? spot : object.spot;
}
/// What goes to `spot`: the objects, with no property that leaves its
/// object out.
export function toward(x, spot, prop) {
  const chosen = prop && propertyOf(x, prop);
  const inSight = !chosen?.objects?.length || chosen.objects.includes(x.objectOf.get(spot));
  return { spot, tab: "objects", ...(inSight ? {} : { prop: null, scene: null }) };
}

/// Whether `row`, an operation or another way in of an object, is one
/// `property` stands against: one that changes what it reads, or one it
/// is said not to be verified against.
export function concerns(x, property, row) {
  const operations = property.operations ?? [];
  if (row.kind === "op") return operations.includes(row.action.name);
  return operations.includes(row.out.like) || x.model.unverified.some((one) => one.property === property.id && one.gap_id && one.gap_id === row.out.gap_id);
}
/// The operations and other ways in of `object`, each once.
export const rowsOf = (object) => object.groups.flatMap((group) => group.rows);

export const settingOf = (x, key) => x.settings.find((one) => one.key === key);
export const propertyOf = (x, id) => x.properties.find((one) => one.id === id);
/// The scenario `id` of any property, with its property.
export function sceneOf(x, id) {
  for (const property of x.properties) for (const scene of property.scenarios) if (scene.id === id) return { property, scene };
  return null;
}
/// The scenario shown of `property`: the one `id`, or the first broken.
export const shownOf = (property, id) => property.scenarios.find((one) => one.id === id) ?? property.scenarios.find((one) => one.status === "broken") ?? property.scenarios[0];

/// The record of a mutation that counts, if it has one: one that no
/// evidence tells of is told with no records at all.
export const recordOf = (mutation) => (mutation.records ?? []).find((one) => one.current) ?? null;
export const resultOf = (mutation) => recordOf(mutation)?.result ?? "not_run";
/// Whether the failed test `name` is a run of this contract, by the name
/// of the run it ends with.
export const isRun = (x, name) => (x.json.runs ?? []).some((run) => name.endsWith(run.name.slice(run.name.indexOf("/") + 1)));
/// Whether `mutation` is made against `property`.
export const against = (mutation, property) => mutation.protects.some(({ id }) => id.split(".")[0] === property.id);

/// A path as it reads, without the folder the repositories are in.
export const short = (file) => file.replace(/^directories\//, "");
export const base = (file) => file.split("/").at(-1);
