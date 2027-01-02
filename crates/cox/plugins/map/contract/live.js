// The run open under the map, and the step of it that is lit: the run
// that breaks a property, or one that comes to a state it speaks of, in
// the module it was found in; or what a function calls; the step the
// pointer is on, and the step pinned by a press. The rows of the run, the
// map and the column at the right each read this, and are told as it
// changes; none keeps a copy.

const START = { prop: null, module: null, run: null, hover: null, pin: null, asked: false };

/// What is open and lit: the property `prop` and the `module` its run
/// is of, none for the main one; which `run` of it, none for the one that
/// breaks it, `reach:<val>` for one that comes to that state, and
/// `calls` for what the function `prop` names calls; the step pointed at,
/// `hover`, and the one pinned, `pin`, by what each is numbered; and whether a run was ever
/// `asked` for or closed by hand, of this contract.
export const live = { ...START };

const hooks = [];
/// Has `hook` told what was open and lit before, as that changes.
export const onLive = (hook) => hooks.push(hook);

function set(next) {
  if (Object.entries(next).every(([name, value]) => live[name] === value)) return;
  const was = { ...live };
  Object.assign(live, next);
  for (const hook of hooks) hook(was);
}

/// The step lit: the one pointed at, or else the one pinned.
export const stepOf = () => live.hover ?? live.pin;

/// Whether the run open is the one that was open at `was`.
export const sameRun = (was) => was.prop === live.prop && was.module === live.module && was.run === live.run;

/// Whether the `run` of the property `prop` in `module` is the one open.
export const isOpen = (prop, module = null, run = null) => live.prop === prop && live.module === (module ?? null) && live.run === run;

/// Opens the `run` of the property `prop` in `module`, with no step lit;
/// `asked` is whether a person did.
export const open = (prop, module = null, asked = true, run = null) => set({ prop, module: module ?? null, run, hover: null, pin: null, asked: live.asked || asked });

/// Closes the run open.
export const shut = () => set({ prop: null, module: null, run: null, hover: null, pin: null, asked: true });

/// Has no run open, where what is shown has none to open.
export const leave = () => set({ prop: null, module: null, run: null, hover: null, pin: null });

/// Takes that the pointer is on the step `n`, or on none.
export const point = (n) => set({ hover: n });

/// Pins the step `n`, or lets go of it where it is the one pinned.
export const pin = (n) => set({ pin: live.pin === n ? null : n });

/// Has the step `n` pinned, whatever was: the same step, as its run is
/// drawn anew with it numbered otherwise.
export const keep = (n) => set({ pin: n });

/// Has no step lit.
export const letGo = () => set({ hover: null, pin: null });

/// The step `by` steps from the one `pinned`, in a run whose last step is
/// `last`: with none pinned, the first going on and the last going back.
export function steppedBy(pinned, by, last) {
  const from = pinned ?? (by > 0 ? -1 : last + 1);
  return Math.max(0, Math.min(last, from + by));
}

/// Pins the step `by` steps on, in a run whose steps are numbered as
/// `all` has them: from the last before one that is there no more.
export function stepBy(by, all) {
  const at = live.pin === null ? null : all.indexOf(placed(live.pin, all));
  set({ hover: null, pin: all[steppedBy(at, by, all.length - 1)] });
}

/// The step `n` among `all`, or where it is there no more, as a step
/// inside a box shut since is not, the one of the run it was under or
/// else the last before it.
export function placed(n, all) {
  if (n === null || all.includes(n)) return n;
  const over = Number.parseInt(n, 10);
  return all.findLast((one) => typeof one === "number" && one <= over) ?? all.at(-1) ?? null;
}

/// Has nothing open, as another contract is shown.
export function forget() {
  Object.assign(live, START);
}
