//! The pattern's own specification beside a contract's code: which of its
//! definitions each switch of the contract is, in the form a contract
//! with a specification of its own writes (see
//! [`crate::contracts::contract::ModelDeclared`]), so that a page shows the two
//! alike. The words are the contract's. Where it says none, there are
//! none.

use super::declared::{Declared, Effect, Ground, Identifies, Keeps, Party, StandsFor, Var};
use super::model::{INSTANCE, LIBRARY, Search, instance, searches, together};
use super::scenario::Scenario;
use crate::contracts::contract::{
    ModelDeclared, ModelIn, ModelLink, ModelPair, ModelPlace, ModelSaid, ModelSeen, ModelSpot,
    ModelTaken,
};
use crate::contracts::refs::Ref;

/// The definitions of [`LIBRARY`] a switch is, the constant first, and
/// the texts that say it, each with the definition it is in.
struct Is {
    var: Var,
    symbols: &'static [&'static str],
    says: &'static [(&'static str, &'static str)],
}

/// The switches that are our own code, in the order of the page.
const OWN: [Is; 8] = [
    Is {
        var: Var::IdentifiesIntent,
        symbols: &["INTENTS"],
        says: &[("INTENTS", "INTENTS")],
    },
    Is {
        var: Var::NewIntentSameBody,
        symbols: &["SECOND"],
        says: &[("send", "SECOND == \"after\"")],
    },
    Is {
        var: Var::SameBodyElsewhere,
        symbols: &["SECOND"],
        says: &[("send", "SECOND == \"elsewhere\"")],
    },
    Is {
        var: Var::MatchBy,
        symbols: &["MATCH_BY", "isSame"],
        says: &[
            ("contract", "MATCH_BY"),
            ("isSame", "MATCH_BY == \"body\" or k.intent == intent"),
        ],
    },
    Is {
        var: Var::Window,
        symbols: &["WINDOW", "isLive"],
        says: &[("contract", "WINDOW"), ("isLive", "now <= k.at + WINDOW")],
    },
    Is {
        var: Var::When,
        symbols: &["WHEN", "isGivenAgain"],
        says: &[
            ("contract", "WHEN"),
            (
                "isGivenAgain",
                "WHEN == \"any\" or (WHEN == \"undelivered_only\" and not(k.delivered))",
            ),
        ],
    },
    Is {
        var: Var::DoubleTapGuard,
        symbols: &["send"],
        says: &[("send", "clients.get(intent).view == Idle")],
    },
    Is {
        var: Var::RetryOnError,
        symbols: &["resend"],
        says: &[("resend", "c.view == CannotTell")],
    },
];

/// Those that libraries and what is around decide.
const AROUND: [Is; 4] = [
    Is {
        var: Var::AutoRetry,
        symbols: &["RESENDS"],
        says: &[("contract", "RESENDS"), ("resend", "c.sends <= RESENDS")],
    },
    Is {
        var: Var::Timeout,
        symbols: &["TIMEOUT"],
        says: &[("contract", "TIMEOUT"), ("sends", "now + TIMEOUT")],
    },
    Is {
        var: Var::SameTx,
        symbols: &["SAME_TX", "stop"],
        says: &[("contract", "SAME_TX"), ("stop", "not(SAME_TX)")],
    },
    Is {
        var: Var::Faults,
        symbols: &["FAULTS"],
        says: &[("contract", "FAULTS")],
    },
];

fn spot(&(within, has): &(&str, &str)) -> ModelSpot {
    ModelSpot::In(ModelIn {
        within: within.to_owned(),
        has: has.to_owned(),
    })
}

fn place(ground: &Ground) -> ModelPlace {
    let (from, to) = ground.lines;
    ModelPlace {
        code: format!("{}:{from}-{to}", ground.file),
        has: ground.has.clone(),
        comment: ground.comment,
        until: None,
    }
}

fn map_refs<'r>(see: impl Iterator<Item = &'r Ref>) -> Vec<Ref> {
    let of_map = see.filter(|see| !matches!(see, Ref::Code(_)));
    of_map.cloned().collect()
}

impl Declared {
    /// The specification every contract of the pattern is an instance of,
    /// beside this one.
    pub fn modelled(&self) -> ModelDeclared {
        let searches = searches(self);
        let all = together(self, |_| false);
        // The one with the most that may go wrong.
        let whole = all.first().or(searches.first());
        let library = whole.map_or_else(Vec::new, |search| {
            vec![
                (INSTANCE.0.to_owned(), instance(search)),
                (LIBRARY.0.to_owned(), LIBRARY.1.to_owned()),
            ]
        });
        let val = |id: &str| {
            let search = searches.iter().find(|search| search.property() == id);
            search.map(Search::sought)
        };
        let properties = self.properties.iter();
        ModelDeclared {
            said: ModelSaid {
                file: LIBRARY.0.to_owned(),
                main: INSTANCE.1.to_owned(),
                scenes: Vec::new(),
                properties: properties
                    .filter_map(|one| Some((one.id.clone(), val(&one.id)?.to_owned())))
                    .collect(),
                reaches: std::collections::BTreeMap::new(),
                pairs: (self.effects().iter().map(|effect| self.counted(effect)))
                    .chain(OWN.iter().map(|is| self.switch(is)))
                    .chain(self.real())
                    .collect(),
                assumptions: (AROUND.iter().map(|is| self.switch(is)))
                    .chain(self.clock())
                    .collect(),
                observed: self
                    .effects()
                    .iter()
                    .map(|one| self.observed(one))
                    .collect(),
                stores: Vec::new(),
                outside: Vec::new(),
                checker: None,
                actors: Vec::new(),
                boundaries: Vec::new(),
                actions: std::collections::BTreeMap::new(),
                shared: Vec::new(),
                unverified: Vec::new(),
                contrasts: Vec::new(),
            },
            library,
            told: Vec::new(),
            words: None,
        }
    }

    /// What the specification counts `effect` as.
    fn count(&self, effect: &Effect) -> (&'static str, &'static str) {
        let place = self.effects().iter().position(|one| one.id == effect.id);
        let matched = self.properties.iter().find_map(|one| match one.keeps {
            Keeps::Matches { .. } if Some(one.of) == place => Some("counts.rest"),
            Keeps::Matches { per: first, .. } if Some(first) == place => Some("counts.first"),
            _ => None,
        });
        let alone = (self.properties.iter())
            .any(|one| !matches!(one.keeps, Keeps::Matches { .. }) && Some(one.of) == place);
        match matched {
            Some(read) if !alone => ("counts", read),
            _ => ("made", "made.get(i)"),
        }
    }

    fn counted(&self, effect: &Effect) -> ModelPair {
        let state = effect.state.iter().map(|state| Ref::State(state.clone()));
        let (symbol, _) = self.count(effect);
        ModelPair {
            id: effect.id.clone(),
            symbols: vec![symbol.to_owned()],
            says: Some(effect.name.clone()),
            see: state.chain(map_refs(effect.see.iter())).collect(),
            links: vec![ModelLink {
                says: effect.name.clone(),
                quint: vec![spot(&(symbol, symbol))],
                ..ModelLink::default()
            }],
            test: effect.reads.clone(),
            ..ModelPair::default()
        }
    }

    fn observed(&self, effect: &Effect) -> ModelSeen {
        ModelSeen {
            id: effect.id.clone(),
            quint: self.count(effect).1.to_owned(),
            by: effect.reads.clone().unwrap_or_default(),
            says: Some(effect.name.clone()),
        }
    }

    fn switch(&self, is: &Is) -> ModelPair {
        let switches = self.world.switches();
        let mut of_party = switches
            .iter()
            .flat_map(|(party, switches)| switches.iter().map(move |switch| (*party, switch)));
        let (party, switch) = of_party.find(|(_, switch)| switch.var == is.var).unzip();
        let at = switch.map_or(&[][..], |switch| switch.at);
        // A request that says nothing of its intent has nothing in the
        // code to show.
        let gap = is.var == Var::IdentifiesIntent
            && self.world.client.identifies_intent.is == Identifies::None;
        let says = switch.and_then(|switch| switch.says.cloned());
        let key = is.var.key();
        let label = key.rsplit('.').next().unwrap_or(key);
        let code = if gap { &[] } else { at };
        ModelPair {
            id: key.to_owned(),
            symbols: is.symbols.iter().map(|&symbol| symbol.to_owned()).collect(),
            says: says.clone(),
            why: switch.and_then(|switch| switch.why.cloned()),
            see: party
                .flatten()
                .map_or_else(Vec::new, |party: &Party| map_refs(party.see.iter())),
            links: vec![ModelLink {
                says: says.unwrap_or_else(|| label.to_owned()),
                quint: is.says.iter().map(spot).collect(),
                code: code.iter().map(place).collect(),
                gap,
                ..ModelLink::default()
            }],
            switches: vec![key.to_owned()],
            state: (is.var == Var::Faults).then_some(ModelTaken::Substituted),
            test: (is.var == Var::Faults)
                .then(|| {
                    self.played(&[StandsFor::Disconnect, StandsFor::Network, StandsFor::Client])
                })
                .flatten(),
            ..ModelPair::default()
        }
    }

    /// What plays one of `parts` in a test.
    fn played(&self, parts: &[StandsFor]) -> Option<String> {
        let inputs = self.grounding.inputs.iter();
        let by: Vec<&str> = inputs
            .filter(|input| parts.contains(&input.stands_for))
            .map(|input| input.by.as_str())
            .collect();
        (!by.is_empty()).then(|| by.join(", "))
    }

    fn clock(&self) -> Option<ModelPair> {
        let by = self.played(&[StandsFor::Clock])?;
        Some(ModelPair {
            id: "clock".to_owned(),
            symbols: vec!["clock".to_owned()],
            links: vec![ModelLink {
                says: "clock".to_owned(),
                quint: vec![spot(&("clock", "clock: int"))],
                ..ModelLink::default()
            }],
            state: Some(ModelTaken::Substituted),
            test: Some(by),
            ..ModelPair::default()
        })
    }

    /// The parts of the real code: each is the action that what it reacts
    /// to happens in, and else the one that handles a request.
    fn real(&self) -> impl Iterator<Item = ModelPair> {
        let server = &self.world.server.party;
        self.grounding.real.iter().map(move |real| {
            let loses = |one: &Scenario| {
                matches!(one, Scenario::AnswerLostClosed | Scenario::AnswerLostSilent)
            };
            let is_lost = !real.reacts.is_empty() && real.reacts.iter().all(|(one, _)| loses(one));
            let (symbol, says) = if is_lost {
                (
                    "answerLost",
                    "kept' = if (silent) kept else told(kept, m.kept, false)",
                )
            } else {
                ("handle", "handle")
            };
            let reacts = real.reacts.iter().map(|(_, reacts)| ModelLink {
                says: reacts.says.clone(),
                quint: vec![spot(&(symbol, says))],
                code: reacts.at.iter().map(place).collect(),
                ..ModelLink::default()
            });
            let whole = ModelLink {
                says: real.says.clone(),
                quint: vec![spot(&(symbol, symbol))],
                code: real.at.iter().map(place).collect(),
                ..ModelLink::default()
            };
            ModelPair {
                id: real.id.clone(),
                symbols: vec![symbol.to_owned()],
                says: Some(real.says.clone()),
                see: map_refs(server.see.iter()),
                links: std::iter::once(whole).chain(reacts).collect(),
                scenarios: (real.reacts.iter())
                    .map(|(scenario, _)| scenario.id().to_owned())
                    .collect(),
                ..ModelPair::default()
            }
        })
    }

    /// The scenarios the switch `key` decides; none of what is no switch.
    pub fn decided_by(&self, key: &str) -> Option<Vec<String>> {
        let switches = self.world.switches();
        let mut switches = switches.iter().flat_map(|(_, switches)| switches);
        let var = switches.find(|switch| switch.var.key() == key)?.var;
        let scenarios = Scenario::of(&self.world).filter(|one| one.vars().contains(&var));
        Some(scenarios.map(|one| one.id().to_owned()).collect())
    }
}
