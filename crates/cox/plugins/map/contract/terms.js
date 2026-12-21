// What a property is made of, as the table of what was verified says
// it: the promise itself where coxd tells one, and not the `val` that
// says it of the parts; then, to open, the promises it is made of, the
// `val` as it is written, what the promise is said of, and what is taken
// to go on happening. Nothing is read of the specification here: coxd
// says what each definition is to the property.

const ROLES = ["contract", "binding", "fairness"];
const FAIR = /\b(weakFair|strongFair)\s*\(/;
const WORD = "implies";
const OPENS = "([{";
const CLOSES = ")]}";

/// What `text`, a property of a whole run, says is to come about: what
/// follows the `implies` that is in nothing, where what is before it is
/// taken to go on happening; else all of it.
export function concludedOf(text) {
  let depth = 0;
  for (let at = 0; at < text.length; at += 1) {
    if (OPENS.includes(text[at])) depth += 1;
    else if (CLOSES.includes(text[at])) depth -= 1;
    else if (depth === 0 && text.startsWith(WORD, at) && !/\w/.test((text[at - 1] ?? "") + (text[at + WORD.length] ?? ""))) return FAIR.test(text.slice(0, at)) ? text.slice(at + WORD.length).trim() : text.trim();
  }
  return text.trim();
}

/// The property `property` as its row says it: the `keyword` it is
/// written with and its text `applied` to the parts; the `promise` it
/// makes, the first that coxd tells, or none; what is to come about,
/// `concluded`, of a whole run that makes a promise; and its terms by
/// what they are to it, with how many there are.
export function saidOf(property) {
  const terms = property.terms ?? [];
  const [contract, binding, fairness] = ROLES.map((role) => terms.filter((one) => one.role === role));
  const liveness = property.kind === "liveness";
  const applied = (property.expr ?? []).map((piece) => piece.text).join("");
  const promise = contract[0] ?? null;
  return { keyword: liveness ? "temporal" : "val", val: property.val ?? null, applied, promise, concluded: promise && liveness ? concludedOf(applied) : null, contract, binding, fairness, count: terms.length };
}

/// Where a term is written: `order_contract.qnt:12`.
export const placeOf = (term) => `${term.file}:${term.line}`;
