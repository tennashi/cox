// The run open under the map, and the step of it that is lit: the run
// that breaks a property, in the module it was found in, the step the
// pointer is on, and the step pinned by a press. The rows of the run,
// the map and the column at the right each read this, and are told as it
// changes; none keeps a copy.

const START = { prop: null, module: null, hover: null, pin: null, asked: false };

/// What is open and lit: the property `prop` and the `module` its run
/// is of, none for the main one; the step pointed at, `hover`, and the
/// one pinned, `pin`, by their numbers; and whether a run was ever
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
export const sameRun = (was) => was.prop === live.prop && was.module === live.module;

/// Whether the run of the property `prop` in `module` is the one open.
export const isOpen = (prop, module = null) => live.prop === prop && live.module === (module ?? null);

/// Opens the run of the property `prop` in `module`, with no step lit;
/// `asked` is whether a person did.
export const open = (prop, module = null, asked = true) => set({ prop, module: module ?? null, hover: null, pin: null, asked: live.asked || asked });

/// Closes the run open.
export const shut = () => set({ prop: null, module: null, hover: null, pin: null, asked: true });

/// Takes that the pointer is on the step `n`, or on none.
export const point = (n) => set({ hover: n });

/// Pins the step `n`, or lets go of it where it is the one pinned.
export const pin = (n) => set({ pin: live.pin === n ? null : n });

/// The step `by` steps from the one `pinned`, in a run whose last step is
/// `last`: with none pinned, the first going on and the last going back.
export function steppedBy(pinned, by, last) {
  const from = pinned ?? (by > 0 ? -1 : last + 1);
  return Math.max(0, Math.min(last, from + by));
}

/// Pins the step `by` steps on, in a run whose last step is `last`.
export const stepBy = (by, last) => set({ hover: null, pin: steppedBy(live.pin, by, last) });

/// Has nothing open, as another contract is shown.
export function forget() {
  Object.assign(live, START);
}
