// A contract of a pattern or a model, as coxd told it, with what the page
// looks up in it: the pairs of its model and the code, the links of each,
// and the properties with their scenarios. Nothing of it is judged here,
// and no place in a file is worked out: each is where coxd says.

const EMPTY = { files: [], properties: [], pairs: [], assumptions: [], observed: [], sources: [], problems: [] };
const HUES = 5;

// A property as the pattern and the model tell it, one under the other.
const merged = (one, modelled) => ({ ...modelled, ...one, expr: modelled?.expr ?? [], val: modelled?.val, found: modelled?.found, scenarios: one?.scenarios ?? [], status: one?.status ?? modelled.status });

/// What `json`, a contract drawn, tells, or nothing when it is told by
/// neither a pattern nor a model.
export function read(json) {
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
    settings,
    tabled: (contract.matrix?.events.length ?? 0) > 0,
    mutations: contract.mutations ?? [],
  };
}

export const pairOf = (x, id) => x.pairs.find((pair) => pair.id === id);
export const pairOfSymbol = (x, symbol) => x.pairs.find((pair) => pair.symbols.includes(symbol));
export const linkOf = (x, key) => x.links.find((link) => link.key === key);
export const settingOf = (x, key) => x.settings.find((one) => one.key === key);
export const propertyOf = (x, id) => x.properties.find((one) => one.id === id);
/// The scenario `id` of any property, with its property.
export function sceneOf(x, id) {
  for (const property of x.properties) for (const scene of property.scenarios) if (scene.id === id) return { property, scene };
  return null;
}
/// The scenario shown of `property`: the one `id`, or the first broken.
export const shownOf = (property, id) => property.scenarios.find((one) => one.id === id) ?? property.scenarios.find((one) => one.status === "broken") ?? property.scenarios[0];

/// The record of a mutation that counts, if it has one.
export const recordOf = (mutation) => mutation.records.find((one) => one.current) ?? null;
export const resultOf = (mutation) => recordOf(mutation)?.result ?? "not_run";
/// Whether the failed test `name` is a run of this contract, by the name
/// of the run it ends with.
export const isRun = (x, name) => (x.json.runs ?? []).some((run) => name.endsWith(run.name.slice(run.name.indexOf("/") + 1)));
/// Whether `mutation` is made against `property`.
export const against = (mutation, property) => mutation.protects.some(({ id }) => id.split(".")[0] === property.id);

/// A path as it reads, without the folder the repositories are in.
export const short = (file) => file.replace(/^directories\//, "");
export const base = (file) => file.split("/").at(-1);
