//! Public, redacted observations of a confirmed programming attempt (ADR 0152).
pub use ersatzrs_domain::AddonMediaListItemAvailability as Availability;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Imported,
    Pending,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NoProvider,
    Ambiguous,
    Unsupported,
    ProviderFailed,
    NotSingle,
    Unavailable,
    Unknown,
    Publication,
    Feed,
    Interrupted,
}

#[derive(Clone, Debug)]
pub struct Programme {
    pub position: i64,
    pub item_id: String,
    pub title: Option<String>,
    pub availability: Availability,
    pub problem: Option<Problem>,
    pub retryable: bool,
}

/// Counts cover the full attempt. Rows belong to a single filtered page.
#[derive(Clone, Debug)]
pub struct Report {
    pub channel_id: i64,
    pub name: String,
    pub package_id: String,
    pub revision: i64,
    pub has_lineup: bool,
    /// The last operation failed and a separate approved bundle is retryable.
    pub has_retained: bool,
    /// Counts and rows refer to that retained bundle, not the failed attempt.
    pub retained: bool,
    pub state: State,
    pub failure: Option<Problem>,
    pub available: i64,
    pub unavailable: i64,
    pub unknown: i64,
    pub filter: Option<Availability>,
    pub page: i64,
    pub pages: i64,
    pub items: Vec<Programme>,
}
