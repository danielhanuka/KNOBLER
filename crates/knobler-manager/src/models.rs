//! Session model choice (ORC-02): only eligible adapters are offered, and the executor that is
//! recorded is exactly the one the owner selected. There is no silent substitution.

use knobler_providers::manifest::Manifest;
use knobler_providers::policy;

/// Model family, used to keep the critic independent of the planner (ORC-09).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Family(pub String);

impl Family {
    pub fn of_vendor(vendor: &str) -> Family {
        Family(vendor.trim().to_ascii_lowercase())
    }

    pub fn normalized(&self) -> Family {
        Family::of_vendor(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub adapter: String,
    pub family: Family,
}

/// What the owner is allowed to pick from.
pub fn offered(manifests: &[Manifest]) -> Vec<Offer> {
    policy::eligible(manifests)
        .into_iter()
        .map(|m| Offer {
            adapter: m.id.clone(),
            family: Family::of_vendor(&m.vendor),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub adapter: String,
    pub model: Option<String>,
    pub family: Family,
    /// The executor string recorded for the session.
    pub executor: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectError {
    Unknown(String),
    Ineligible(String),
}

impl SelectError {
    pub fn hebrew(&self) -> String {
        match self {
            SelectError::Unknown(a) => format!("המתאם \"{a}\" אינו מוכר."),
            SelectError::Ineligible(a) => {
                format!("המתאם \"{a}\" אינו כשיר: אין הוכחה לחיוב כלול במנוי.")
            }
        }
    }
}

pub fn select(
    manifests: &[Manifest],
    adapter: &str,
    model: Option<&str>,
) -> Result<Selection, SelectError> {
    let m = manifests
        .iter()
        .find(|m| m.id == adapter)
        .ok_or_else(|| SelectError::Unknown(adapter.into()))?;
    policy::dispatch_gate(m).map_err(|_| SelectError::Ineligible(adapter.into()))?;
    Ok(Selection {
        adapter: m.id.clone(),
        model: model.map(str::to_string),
        family: Family::of_vendor(&m.vendor),
        executor: policy::executor_label(m, model),
    })
}

/// Cascade routing: the first eligible adapter of a different family than `avoid`, in the
/// given order. Used to pick the critic. `avoid` is normalized, so `Anthropic` and
/// `anthropic` name the same family.
pub fn cascade_other_family(manifests: &[Manifest], avoid: &Family) -> Option<Selection> {
    let avoid = avoid.normalized();
    offered(manifests)
        .into_iter()
        .find(|o| o.family != avoid)
        .and_then(|o| select(manifests, &o.adapter, None).ok())
}
