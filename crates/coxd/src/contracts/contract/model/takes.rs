//! The actions the `step` of a module chooses among, and a copy of the
//! module that tells which of them each step took, for a run to be
//! looked for that takes one of them: a run of any other `val` shows
//! only the actions it happens to need.
//!
//! The copy is the module as it is written with a variable more, and an
//! `init` and a `step` beside its own that set it. Each branch of the
//! `any { … }` in `step` sets it to the action the branch calls, through
//! the actions that only choose among others, so that the copy takes the
//! steps the module takes and no other.

use std::fmt::Write as _;

use tree_sitter::Node;

use super::cards::Scope;
use super::quint::{Def, Kind, Spec, body};
use super::syntax::{Is, Syntax, each, first, within};

/// What the copy's own `init` and `step` are named.
pub(crate) const INIT: &str = "__cox_init";
pub(crate) const STEP: &str = "__cox_step";
/// The variable that has the action the last step took.
pub(crate) const TAKEN: &str = "__cox_taken";
/// What the `val`s are named that tell whether it was each of them,
/// before the place of the action.
const TOOK: &str = "__cox_took_";

/// How far actions that only choose among others are followed.
const DEEP: usize = 8;

/// A module once more, which tells the action each step took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Takes {
    /// What the copy is called.
    pub main: String,
    /// The file of the specification the module is in, for a copy of it
    /// to end with `text`.
    pub file: String,
    pub text: String,
    /// The actions, each once, in the order `step` has them.
    pub actions: Vec<String>,
}

impl Takes {
    /// The `val` of the copy that is true once the action at `nth` was
    /// taken last.
    pub fn took(nth: usize) -> String {
        format!("{TOOK}{nth}")
    }
}

/// The copy of `module` of `spec`: none where it is not there, or has no
/// `step` that names an action, and why where a copy would not take the
/// steps it takes.
pub(crate) fn takes_of(spec: &Spec, module: &str) -> Result<Option<Takes>, String> {
    let scope = Scope::of(spec);
    let Some(own) = scope.module(module) else {
        return Ok(None);
    };
    let Some((within, step)) = scope.said_in(own, None, "step") else {
        return Ok(None);
    };
    let Some(step) = body(scope.file(within).node(step)) else {
        return Ok(None);
    };
    let mut told = Told {
        scope: &scope,
        spec,
        within,
        syntax: &scope.file(within).syntax,
        actions: Vec::new(),
    };
    let steps = told.chosen(step, 0);
    let actions = told.actions;
    if actions.is_empty() {
        return Ok(None);
    }
    let imported = if within == own {
        String::new()
    } else {
        brought(&scope, own, within)?
    };
    let main = format!("__cox_takes_{module}");
    let took = actions
        .iter()
        .enumerate()
        .map(|(nth, action)| format!("  val {} = {TAKEN} == \"{action}\"\n", Takes::took(nth)));
    let added = format!(
        "\n{imported}  var {TAKEN}: str\n  action {INIT} = all {{ init, {TAKEN}' = \"\" }}\n  \
         action {STEP} = {steps}\n{}",
        took.collect::<String>()
    );
    Ok(spec
        .ending_with(module, &main, &added)
        .map(|(place, text)| Takes {
            main,
            file: spec.files[place].name.clone(),
            text,
            actions,
        }))
}

/// The imports of the module `from`, as the module `own` writes them,
/// which has the `step` of `from` in it. One that gives constants is
/// another copy of its module, and so is each module that `from` imports
/// where `own` gives constants to `from`: the variables of such a copy
/// are not those that `step` changes.
fn brought(scope: &Scope<'_>, own: usize, from: usize) -> Result<String, String> {
    let given = (scope.imports(own).iter())
        .any(|import| !import.given.is_empty() && scope.module(&import.module) == Some(from));
    let (to, at) = (&scope.file(own).name, &scope.file(from).name);
    let mut all = String::new();
    for import in scope.imports(from) {
        let module = scope.module(&import.module);
        let stateful = module.is_none_or(|module| scope.keeps_state(module));
        if !import.given.is_empty() || given && stateful {
            return Err(format!(
                "its `step` is in a module that has a copy of its own of `{}`",
                import.module
            ));
        }
        all.push_str("  ");
        all.push_str(&import.says);
        if to != at {
            let folder = |name: &str| name.rsplit_once('/').map(|(to, _)| to.to_owned());
            if folder(to) != folder(at) {
                return Err("its `step` is in a file of another folder".to_owned());
            }
            if import.file.is_none() {
                let name = at.rsplit('/').next().unwrap_or_default();
                let name = name.strip_suffix(".qnt").unwrap_or(name);
                let _ = write!(all, " from \"./{name}\"");
            }
        }
        all.push('\n');
    }
    Ok(all)
}

/// The actions told so far, as `step` is read in the module `within`,
/// which is of the text `syntax`.
struct Told<'s> {
    scope: &'s Scope<'s>,
    spec: &'s Spec,
    within: usize,
    syntax: &'s Syntax,
    actions: Vec<String>,
}

impl<'s> Told<'s> {
    /// `node` with each branch of its `any { … }` telling the action it
    /// calls, or the whole where it has none. Of one with several, no
    /// one action is what it takes.
    fn chosen(&mut self, node: Node<'s>, deep: usize) -> String {
        let mut all = choosing(node);
        let Some(any) = all.next() else {
            return self.branch(node, deep);
        };
        let (Some(open), Some(close)) = (first(any, "{"), first(any, "}")) else {
            return telling(self.syntax.text(node), "");
        };
        if all.any(|other| other.start_byte() >= any.end_byte()) {
            return telling(self.syntax.text(node), "");
        }
        let mut told = self.syntax.text[node.start_byte()..open.end_byte()].to_owned();
        for choice in each(any, "choice") {
            told.push_str("\n    ");
            told.push_str(&self.branch(choice, deep));
            told.push(',');
        }
        told.push_str("\n  ");
        told.push_str(&self.syntax.text[close.start_byte()..node.end_byte()]);
        told
    }

    /// A branch of an `any { … }`, telling the action it calls: that
    /// one's own branches where it only chooses among others and is of
    /// the module `step` is in, whose names it is written with, and
    /// nothing where it calls none.
    fn branch(&mut self, node: Node<'s>, deep: usize) -> String {
        let text = self.syntax.text(node);
        if choosing(node).next().is_some() {
            return if deep < DEEP {
                self.chosen(node, deep + 1)
            } else {
                telling(text, "")
            };
        }
        let Some((said, module, def)) = self.called(node) else {
            return telling(text, "");
        };
        if deep < DEEP && text == said && module == Some(self.within) {
            let body = body(self.scope.file(self.within).node(def));
            if let Some(body) = body.filter(|body| body.kind() == "any_expression") {
                return self.chosen(body, deep + 1);
            }
        }
        if !self.actions.contains(&said) {
            self.actions.push(said.clone());
        }
        telling(text, &said)
    }

    /// The first action that `node` names, as it names it, with the
    /// module it is written in, where that is known.
    fn called(&self, node: Node<'_>) -> Option<(String, Option<usize>, &'s Def)> {
        let words = self.syntax.words(node.byte_range());
        let mut names = words.iter().enumerate().filter(|(nth, word)| {
            let next = words.get(nth + 1).map(|next| next.text);
            word.is == Is::Name && word.text != "unchanged" && next != Some("::")
        });
        names.find_map(|(nth, word)| {
            let of = (nth > 1 && words[nth - 1].text == "::").then(|| words[nth - 2].text);
            let known = self.scope.said_in(self.within, of, word.text);
            let (module, def) = match known {
                Some((module, def)) => (Some(module), def),
                None => (None, self.spec.def(word.text)?.1),
            };
            let said = of.map_or_else(|| word.text.to_owned(), |of| format!("{of}::{}", word.text));
            (def.kind == Kind::Action).then_some((said, module, def))
        })
    }
}

fn telling(text: &str, action: &str) -> String {
    format!("all {{ {text}, {TAKEN}' = \"{action}\" }}")
}

/// Each `any { … }` in `node`, the outer before what is in it.
fn choosing(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    within(node).filter(|one| one.kind() == "any_expression")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "\
module orders {
  const DEDUP: bool
  var sent: int
  action init = sent' = 0
  // Sends it.
  action send(n: int): bool = all { DEDUP implies sent < 1, sent' = sent + n }
  action resend = { nondet n = Set(1, 2).oneOf() send(n) }
  action lose = sent' = 0
  action faults = any { lose, sent' = 9 }
  action step = { nondet n = Set(1, 2).oneOf() any { send(n), resend, faults, all { sent > 0, lose } } }
}
module now { import orders(DEDUP = true).* }
module idle { var x: int action init = x' = 0 action step = x' = x }
";

    fn read(files: &[(&str, &str)], module: &str) -> Result<Option<Takes>, String> {
        let files = files
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()));
        takes_of(&Spec::read(&files.collect::<Vec<_>>(), None), module)
    }

    fn of(module: &str) -> Option<Takes> {
        read(&[("orders.qnt", SPEC)], module).unwrap()
    }

    fn step_of(text: &str) -> (Vec<String>, String) {
        let takes = read(&[("a.qnt", text)], "main").unwrap().unwrap();
        let (_, step) = takes.text.split_once(&format!("action {STEP} = ")).unwrap();
        let (step, _) = step.split_once(" val __cox_took_0").unwrap_or((step, ""));
        (
            takes.actions,
            step.split_whitespace().collect::<Vec<_>>().join(" "),
        )
    }

    #[test]
    fn each_branch_of_step_tells_the_action_it_calls() {
        let takes = of("now").unwrap();
        assert_eq!(takes.main, "__cox_takes_now");
        assert_eq!(takes.file, "orders.qnt");
        assert_eq!(takes.actions, ["send", "resend", "lose"]);
        let said: Vec<&str> = takes.text.split_whitespace().collect();
        assert_eq!(
            said.join(" "),
            "module __cox_takes_now { import orders(DEDUP = true).* var __cox_taken: str action \
             __cox_init = all { init, __cox_taken' = \"\" } action __cox_step = { nondet n = \
             Set(1, 2).oneOf() any { all { send(n), __cox_taken' = \"send\" }, all { resend, \
             __cox_taken' = \"resend\" }, any { all { lose, __cox_taken' = \"lose\" }, all { \
             sent' = 9, __cox_taken' = \"\" }, }, all { all { sent > 0, lose }, __cox_taken' = \
             \"lose\" }, } } val __cox_took_0 = __cox_taken == \"send\" val __cox_took_1 = \
             __cox_taken == \"resend\" val __cox_took_2 = __cox_taken == \"lose\" }"
        );
    }

    #[test]
    fn a_module_whose_step_calls_no_action_has_none_to_look_for() {
        assert_eq!(of("idle"), None);
        assert_eq!(of("gone"), None);
    }

    #[test]
    fn a_group_of_actions_is_that_of_the_module_step_is_in() {
        let (actions, step) = step_of(
            "module other { var y: int action lose = y' = 0 action faults = any { lose } }
module main {
  import other as O
  var x: int
  action drop = x' = 0
  action faults = any { drop }
  action step = any { faults, all { O::lose, x' = x }, O::faults }
}
",
        );
        assert_eq!(actions, ["drop", "O::lose", "O::faults"]);
        assert!(
            step.contains("any { all { drop, __cox_taken' = \"drop\" }, }"),
            "{step}"
        );
        assert!(
            step.contains("all { O::faults, __cox_taken' = \"O::faults\" }"),
            "{step}"
        );
    }

    #[test]
    fn a_branch_that_chooses_twice_tells_no_action() {
        let (actions, step) = step_of(
            "module main {
  var x: int
  var y: int
  action a = x' = 0
  action b = x' = 1
  action c = y' = 0
  action step = any { all { any { a, b }, any { c } }, all { any { a, b }, y' = 2 } }
}
",
        );
        assert_eq!(actions, ["a", "b"]);
        assert!(
            step.starts_with("any { all { all { any { a, b }, any { c } }, __cox_taken' = \"\" }, all { any { all { a,"),
            "{step}"
        );
    }

    #[test]
    fn a_step_of_another_module_brings_what_it_imports() {
        let types = "module types { pure val IDS = Set(1) }";
        let orders = |import: &str| {
            format!(
                "module here {{ var z: int }}
module orders {{
  const N: int
  {import}
  var s: int
  action init = s' = 0
  action send = s' = N
  action step = any {{ all {{ IDS.size() > 0, send }} }}
}}
"
            )
        };
        let main = "module main { import orders(N = 1).* from \"./orders\" }";
        let read = |import: &str| {
            let orders = orders(import);
            read(
                &[
                    ("s/main.qnt", main),
                    ("s/orders.qnt", &orders),
                    ("s/types.qnt", types),
                ],
                "main",
            )
        };
        let text = |import: &str| read(import).unwrap().unwrap().text;
        assert!(
            text("import types.* from \"./types\"")
                .contains("\n  import types.* from \"./types\"\n")
        );
        assert!(text("import types.*").contains("\n  import types.* from \"./orders\"\n"));
        assert!(read("import here as H").unwrap_err().contains("`here`"));
        assert!(
            read("import types(K = 1) as T")
                .unwrap_err()
                .contains("`types`")
        );
    }
}
