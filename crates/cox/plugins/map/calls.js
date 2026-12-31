// What a function calls and writes, in the order of its code, as steps
// between the cards that stand for it all on the map as it is open now.
// coxd tells a graph of functions, each once; how far it is followed is
// what the map has open. A box, a folder or a part shut is one card: what
// goes on inside it is left out, and of one called from elsewhere, what
// it does in turn is too. The order is that of the code, every branch of
// it told; it says what may be called, not what a run did.

/// The most steps drawn at once: how many more there are is said.
export const STEPS_MOST = 300;

/// What follows from the function `root` of `functions`, as coxd tells
/// them by key: its `steps` between the cards `standing` says stand for
/// the nodes now, how many were `left` out past `most`, and the functions
/// it leads to that are not among `functions`, `wanted`. Nothing where
/// `root` is not.
///
/// A function is followed the first time it is come to alone, so one that
/// calls itself, however far around, ends: a later step to it is told
/// `again`. A step into what is shut, which has more to it, is `deeper`.
/// One to a function `told` on its own is left out, with what follows.
export function callsFrom(functions, root, standing, most = STEPS_MOST, told = new Set()) {
  if (!functions[root]) return null;
  const steps = [];
  const followed = new Set();
  const wanted = new Set();
  let left = 0;
  const follow = (key) => {
    const caller = functions[key];
    if (!caller) {
      wanted.add(key);
      return;
    }
    if (followed.has(key)) return;
    followed.add(key);
    const from = standing(caller.node);
    for (const step of caller.steps) {
      if (!step.writes && told.has(step.key)) continue;
      const to = standing(step.node);
      const apart = from === caller.node && to === step.node;
      const inside = from === to && !apart;
      const enters = !step.writes && (inside || to === step.node);
      const again = enters && followed.has(step.key);
      if (!inside) {
        if (steps.length < most) steps.push({ ...step, in: key, by: caller.name, file: caller.file, of: caller.node, from, to, again, deeper: !step.writes && !enters && (functions[step.key]?.steps.length ?? 0) > 0 });
        else left += 1;
      }
      if (enters) follow(step.key);
    }
  };
  follow(root);
  return { steps, left, wanted: [...wanted] };
}

/// The cards `steps` go between, from `first`, in the order they are come
/// to.
export const cardsOf = (first, steps) => [...new Set([first, ...steps.flatMap((step) => [step.from, step.to])])];

/// What a step is called: `add()`, the field it `writes`, a route by its
/// method and path, or of a constructor, its type.
export function calledOf(step) {
  if (step.writes || step.name.includes(" ")) return step.name;
  return step.name === "<constructor>" ? `new ${step.key.split(/::|\//).at(-2)}()` : `${step.name}()`;
}

/// What the step lights on the map: the cards of who calls and who is
/// called, the line between them, and a field it writes, at its type.
export function lightOf(step) {
  if (!step) return null;
  const nodes = [...new Set([step.of, step.node])];
  const wrote = { name: step.name, text: "written", changed: true, tone: "normal", title: `${step.by} writes ${step.name}` };
  return {
    nodes,
    line: nodes.length > 1 ? { from: step.of, to: step.node } : null,
    tone: "normal",
    says: `Step ${step.n} \u00b7 ${step.writes ? `${step.by} writes ${step.name}` : calledOf(step)}`,
    states: step.writes ? { nodes: [{ id: step.node, changed: true, tone: "normal", entries: [wrote] }], lines: [] } : null,
  };
}

/// Where the code of a step is: the function it is `in`, and the name of
/// it that calls or writes, by its place among them, `nth`; or with none,
/// the `line` it is declared on, as the index has it.
export const codeOf = (step) => (step ? { key: step.in, nth: step.nth ?? null, line: step.line } : null);
