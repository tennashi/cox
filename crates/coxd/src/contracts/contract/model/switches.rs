//! The switches of a contract's own specification: each constant that
//! something is said to hold only with (`CHECKED implies …`), which a
//! module that is run gives `true`. A property that holds may hold
//! whatever a switch is, so each module is run once more with one switch
//! given `false`, in a module made of it here and never written into the
//! contract's folder, for the properties that hold in it. What that
//! tells of a switch is judged in one place, [`judged`], for the check
//! that prints it and the page that shows it.

use serde::Serialize;

use super::quint::Spec;
use super::vals::{Is, Ran};

/// A switch, by its constant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Switch {
    pub name: String,
    /// Each module that is run and gives it `true`, with the switch off.
    pub off: Vec<Off>,
}

/// A module that is run, as it is with one switch off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Off {
    /// The module as it is written.
    pub module: String,
    /// The module made of it, by its name.
    pub main: String,
    /// The file of the specification the module is in, for a copy of it
    /// to end with `text`.
    pub file: String,
    pub text: String,
}

impl Switch {
    /// The switches of `spec`, each off in those of `modules` that give
    /// it `true`.
    pub(super) fn all(spec: &Spec, modules: &[&str]) -> Vec<Self> {
        let switch = |name: &str| Self {
            name: name.to_owned(),
            off: (modules.iter())
                .filter_map(|module| {
                    let main = format!("__cox_off_{module}_{name}");
                    let (place, text) = spec.off(module, name, &main)?;
                    Some(Off {
                        module: (*module).to_owned(),
                        main,
                        file: spec.files[place].name.clone(),
                        text,
                    })
                })
                .collect(),
        };
        spec.switches().into_iter().map(switch).collect()
    }

    /// What was found of each of `vals` in each module the switch is
    /// turned off in: `on` with the module as it is written, and `off`
    /// with the switch off.
    pub fn cells<'c>(
        &'c self,
        vals: &[&'c str],
        on: &dyn Fn(&str, &str) -> Is,
        off: &dyn Fn(&str, &str) -> Option<&'c Ran>,
    ) -> Vec<Cell<'c>> {
        let modules = self.off.iter().map(|off| off.module.as_str());
        let cells = modules.flat_map(|module| {
            vals.iter().map(move |val| Cell {
                module,
                val,
                on: on(module, val),
                off: off(module, val),
            })
        });
        cells.collect()
    }
}

/// The switches of the specification of `files`, each its name and its
/// text, each off in those of `modules` that give it `true`.
pub(crate) fn switches_of(files: &[(String, String)], modules: &[&str]) -> Vec<Switch> {
    Switch::all(&Spec::read(files, None), modules)
}

/// A `bool` constant of a specification that is no switch, though a
/// definition uses it and a module that is run gives it `true`: it is
/// before no `implies`, as in `if (CHECKED and …)`, so no run turns it
/// off alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlainFlag {
    pub name: String,
    /// The modules that are run and give it `true`.
    pub on: Vec<String>,
}

/// The [`PlainFlag`]s of the specification of `files`, each its name
/// and its text, of which `modules` are run.
pub(crate) fn plain_flags_of(files: &[(String, String)], modules: &[&str]) -> Vec<PlainFlag> {
    let spec = Spec::read(files, None);
    let flags = spec.plain_flags(modules).into_iter();
    let flags = flags.map(|(name, on)| PlainFlag {
        name: name.to_owned(),
        on: on.into_iter().map(str::to_owned).collect(),
    });
    flags.collect()
}

/// What was found of a `val` in a module that gives a switch `true`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell<'c> {
    pub module: &'c str,
    pub val: &'c str,
    /// With the module as it is written.
    pub on: Is,
    /// With the switch off: none where it was not looked for, or for a
    /// specification that is another now.
    pub off: Option<&'c Ran>,
}

impl Cell<'_> {
    /// Whether the `val` holds with the switch on, and breaks with it
    /// off.
    fn guarded(&self) -> bool {
        self.on == Is::Holds && self.off.is_some_and(|ran| ran.breaks)
    }

    /// Whether the `val` holds with the switch on, and was not tried
    /// with it off.
    pub fn untried(&self) -> bool {
        self.on == Is::Holds && self.off.is_none()
    }
}

/// What turning a switch off alone tells of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Switched {
    /// A property that holds with it on breaks with it off.
    Guards,
    /// Every property that holds with it on holds with it off too: it
    /// may guard nothing that a property says.
    Idle,
    /// No property holds with it on, in any module that gives it
    /// `true`, so nothing tells what it guards.
    Undecided,
    /// Not tried with it off, or for a specification that is another
    /// now.
    NotRun,
}

/// What `cells`, all that was found with one switch, tell of it, and
/// those in which a `val` breaks with it off alone.
pub(crate) fn judged<'c>(cells: &[Cell<'c>]) -> (Switched, Vec<Cell<'c>>) {
    let guarded: Vec<Cell<'c>> = (cells.iter().copied()).filter(Cell::guarded).collect();
    let unknown = |cell: &Cell<'_>| cell.untried() || matches!(cell.on, Is::NotRun | Is::Stale);
    let is = if !guarded.is_empty() {
        Switched::Guards
    } else if cells.iter().any(unknown) {
        Switched::NotRun
    } else if cells.iter().any(|cell| cell.on == Is::Holds) {
        Switched::Idle
    } else {
        Switched::Undecided
    };
    (is, guarded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::pattern::Tried;

    const SPEC: &str = "\
module orders {
  const DEDUP: bool
  const KEEPS: bool
  const STRICT: bool
  const FAULTS: Set[str]
  var sent: int
  action send = all { DEDUP implies sent < 1, sent' = sent + 1 }
  // STRICT implies nothing: a comment is no use of it.
  val once = sent <= 1
}
// A calm day.
module now { import orders(DEDUP = true, KEEPS = true, STRICT = false, FAULTS = Set()).* }
module lost { import orders(DEDUP = true, KEEPS = false, STRICT = true, FAULTS = Set(\"lost\")).* }
module bare { import orders(DEDUP = false, KEEPS = false, STRICT = false, FAULTS = Set()).* }
";
    const KEPT: &str = "module kept {\n  import orders.*\n  val all = orders.filter(o => KEEPS implies o.at > 0)\n}\n";

    #[test]
    fn a_switch_is_off_in_each_module_that_gives_it_true() {
        let files = [
            ("orders.qnt".to_owned(), SPEC.to_owned()),
            ("lib/kept.qnt".to_owned(), KEPT.to_owned()),
        ];
        let switches = switches_of(&files, &["now", "lost", "bare", "gone"]);
        let of: Vec<String> = (switches.iter())
            .flat_map(|switch| {
                let off = switch.off.iter();
                off.map(|off| format!("{} {} {} {}", switch.name, off.module, off.main, off.file))
            })
            .collect();
        assert_eq!(
            of,
            [
                "DEDUP now __cox_off_now_DEDUP orders.qnt",
                "DEDUP lost __cox_off_lost_DEDUP orders.qnt",
                "KEEPS now __cox_off_now_KEEPS orders.qnt",
            ],
            "STRICT is before no `implies`, and FAULTS is no switch"
        );
        assert_eq!(
            switches[1].off[0].text,
            "module __cox_off_now_KEEPS { import orders(DEDUP = true, KEEPS = false, STRICT = \
             false, FAULTS = Set()).* }"
        );
    }

    #[test]
    fn a_bool_constant_used_before_no_implies_is_told_where_it_is_given_true() {
        let spec = "\
module orders {
  const DEDUP: bool
  const DEADLINE_CHECK: bool
  const UNUSED: bool
  const LATE: bool
  const WITHIN: int
  var sent: int
  action send = all {
    DEDUP implies sent < 1,
    if (DEADLINE_CHECK and sent > WITHIN) sent' = sent else sent' = sent + 1,
  }
  action late = all { LATE, sent' = sent }
}
module now { import orders(DEDUP = true, DEADLINE_CHECK = true, UNUSED = true, LATE = false, WITHIN = 1).* }
module lost { import orders(DEDUP = true, DEADLINE_CHECK = true, UNUSED = true, LATE = false, WITHIN = 1).* }
module bare { import orders(DEDUP = false, DEADLINE_CHECK = false, UNUSED = true, LATE = false, WITHIN = 1).* }
";
        let files = [("orders.qnt".to_owned(), spec.to_owned())];
        let flags = plain_flags_of(&files, &["now", "lost", "bare"]);
        assert_eq!(
            flags,
            [PlainFlag {
                name: "DEADLINE_CHECK".to_owned(),
                on: vec!["now".to_owned(), "lost".to_owned()],
            }],
            "DEDUP is a switch, UNUSED is used by nothing, LATE is `true` nowhere, and WITHIN \
             is no `bool`"
        );
        assert_eq!(plain_flags_of(&files, &["bare"]), []);
    }

    fn ran(breaks: bool) -> Ran {
        Ran {
            ending: None,
            distinct_states: None,
            checker: None,
            val: "once".to_owned(),
            seeks: crate::contracts::contract::ValSeeks::Break,
            scene: None,
            off: Some("DEDUP".to_owned()),
            of: String::new(),
            breaks,
            reached: false,
            tried: Tried { runs: 10, steps: 5 },
            steps: Vec::new(),
            itf: None,
        }
    }

    fn cell<'c>(module: &'c str, on: Is, off: Option<&'c Ran>) -> Cell<'c> {
        Cell {
            module,
            val: "once",
            on,
            off,
        }
    }

    #[test]
    fn a_switch_is_judged_by_what_breaks_with_it_off_alone() {
        let (broke, held) = (&ran(true), &ran(false));
        let is = |cells: &[Cell<'_>]| judged(cells).0;

        let cells = [
            cell("now", Is::Holds, Some(held)),
            cell("lost", Is::Holds, Some(broke)),
            cell("late", Is::Breaks, None),
            cell("edited", Is::Holds, None),
        ];
        let (found, guarded) = judged(&cells);
        assert_eq!(found, Switched::Guards);
        assert_eq!(guarded, [cells[1]]);

        assert_eq!(
            is(&[cells[0], cell("late", Is::Breaks, None)]),
            Switched::Idle
        );
        assert_eq!(is(&[cell("late", Is::Breaks, None)]), Switched::Undecided);
        assert_eq!(is(&[]), Switched::Undecided, "no module gives it `true`");
        // What breaks with it on tells nothing, whatever a line says.
        assert_eq!(
            is(&[cell("late", Is::Breaks, Some(broke))]),
            Switched::Undecided
        );
        assert_eq!(is(&[cells[0], cells[3]]), Switched::NotRun);
        assert_eq!(
            is(&[cells[0], cell("edited", Is::Stale, Some(held))]),
            Switched::NotRun
        );
        assert_eq!(is(&[cell("new", Is::NotRun, None)]), Switched::NotRun);
    }
}
