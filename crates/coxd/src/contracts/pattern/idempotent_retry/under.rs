//! Where a contract's page shows a run, so that the page of the run can
//! lead there.

use serde::Serialize;

use super::declared::Declared;
use super::model::{searches, together};
use super::run::drawn::{Finding, Told};
use super::scenario::Scenario;
use super::status::By;
use crate::contracts::trace::Judged;

/// A property, alone or in one of its scenarios, by their ids.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Under {
    pub property: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<&'static str>,
}

impl Under {
    /// As a check, and the page's address, name it.
    pub(crate) fn target(&self) -> String {
        let property = &self.property;
        self.scenario.map_or_else(
            || property.clone(),
            |scenario| format!("{property}.{scenario}"),
        )
    }
}

/// Where a run that came to `told` is shown: of one the model made, by
/// the question it is the answer to, which its tool says, and of another
/// by what it breaks, or else by the first property that is tried with
/// what happened in it.
pub(crate) fn under(declared: &Declared, told: &Told, by: &By) -> Option<Under> {
    if let By::Model(tool) = by {
        let mut asked = searches(declared);
        asked.extend(together(declared, |_| false));
        let of_it = asked.iter().find(|one| Some(one.tool()) == *tool)?;
        return Some(Under {
            property: of_it.property().to_owned(),
            scenario: of_it.scenario().map(Scenario::id),
        });
    }
    let each = || declared.properties.iter().zip(&told.each);
    let broken = |finding: &Finding| finding.verdict.is == Judged::NonConformant;
    let tried = |finding: &Finding| finding.scenario.is_some();
    let found = each()
        .find(|(_, finding)| broken(finding) && tried(finding))
        .or_else(|| each().find(|(_, finding)| broken(finding)))
        .or_else(|| each().find(|(_, finding)| tried(finding)));
    found.map(|(property, finding)| Under {
        property: property.id.clone(),
        scenario: finding.scenario.map(Scenario::id),
    })
}
