//! An operator review of one immutable upload, identified before publication.
use serde::{Deserialize, Serialize};

/// A token belongs to one profile and expires while an upload awaits confirmation.
/// The add-on case carries the validated package manifest used by the caller.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AddonFileReview<M> {
    pub token: String,
    pub package: AddonFileKind<M>,
}

/// Installing an add-on and importing offers have distinct review consequences.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AddonFileKind<M> {
    Addon {
        manifest: Box<M>,
    },
    Repository {
        id: String,
        name: String,
        offers: usize,
    },
}
