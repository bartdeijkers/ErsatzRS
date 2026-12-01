//! Exact historical request bytes, without source or invocation authority.

use super::{
    failure, limit, map_only, Required, TeletextDesignDocumentBudget, TeletextDesignDocumentError,
    TeletextDesignDocumentFailure,
};
use crate::teletext_channel_documents::TeletextChannelRequestTemplates;
use ersatzrs_addon_contract::{TeletextPagesRequest, MAX_TELETEXT_PAGES_INPUT_BYTES};
use ersatzrs_core::repositories::TeletextGuideSourceFence;
use ersatzrs_domain::{TeletextChannelSelectionSnapshot, TeletextPageContract};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

const INPUT_VERSION: u16 = 1;

/// Historical guide inputs, not authenticated invocation or source receipts.
/// The optional parent distinguishes legacy absence from a captured Off state.
pub struct TeletextSavedGuideInputs {
    v1: Option<Vec<u8>>,
    v2: Option<Vec<u8>>,
    v3: Option<Vec<u8>>,
    has_guide_channels: bool,
}

impl TeletextSavedGuideInputs {
    /// Borrow original UTF-8 request bytes for an actually selected contract.
    #[must_use]
    pub fn request(&self, contract: TeletextPageContract) -> Option<&[u8]> {
        match contract {
            TeletextPageContract::V1 => self.v1.as_deref(),
            TeletextPageContract::V2 => self.v2.as_deref(),
            TeletextPageContract::V3 => self.v3.as_deref(),
        }
    }

    /// Page assignments from the exact v3 request retained with this edition.
    #[must_use]
    pub fn page_layout(&self) -> Option<String> {
        let request = self.request(TeletextPageContract::V3)?;
        TeletextPagesRequest::from_json_for_schema(request, 3)
            .ok()?
            .page_layout
    }

    /// Whether canonically validated invocation inputs contained guide channels.
    /// Even an empty programme list carries source-dependent channel identity.
    /// False identifies frozen inputs, not current clock/guide freshness.
    #[must_use]
    pub const fn has_guide_channels(&self) -> bool {
        self.has_guide_channels
    }
}

impl fmt::Debug for TeletextSavedGuideInputs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TeletextSavedGuideInputs")
            .field("v1_bytes", &self.v1.as_ref().map(Vec::len))
            .field("v2_bytes", &self.v2.as_ref().map(Vec::len))
            .field("v3_bytes", &self.v3.as_ref().map(Vec::len))
            .field("has_guide_channels", &self.has_guide_channels)
            .finish()
    }
}

#[derive(Default)]
pub(super) struct OptionalGuideInputs(pub Option<StoredGuideInputs>);

impl OptionalGuideInputs {
    pub(super) fn is_absent(&self) -> bool {
        self.0.is_none()
    }
}

impl<'de> Deserialize<'de> for OptionalGuideInputs {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        StoredGuideInputs::deserialize(deserializer).map(|value| Self(Some(value)))
    }
}

impl Serialize for OptionalGuideInputs {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

#[derive(Serialize)]
pub(super) struct StoredGuideInputs {
    input_version: u16,
    v1: Required<String>,
    v2: Required<String>,
    #[serde(skip_serializing_if = "optional_v3_absent")]
    v3: OptionalV3Request,
}

// Missing denotes a legacy/unselected V3 request. Explicit null is rejected;
// a captured V3 request is always an actual string under its separate wire cap.
#[derive(Default, Serialize)]
struct OptionalV3Request(Option<String>);

impl<'de> Deserialize<'de> for OptionalV3Request {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|value| Self(Some(value)))
    }
}

fn optional_v3_absent(value: &OptionalV3Request) -> bool {
    value.0.is_none()
}

impl<'de> Deserialize<'de> for StoredGuideInputs {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            input_version: u16,
            v1: Required<String>,
            v2: Required<String>,
            #[serde(default)]
            v3: OptionalV3Request,
        }
        let fields: Fields = map_only(deserializer)?;
        Ok(Self {
            input_version: fields.input_version,
            v1: fields.v1,
            v2: fields.v2,
            v3: fields.v3,
        })
    }
}

impl StoredGuideInputs {
    pub(super) fn restore(
        self,
        selection: &TeletextChannelSelectionSnapshot,
        generation: &str,
        budget: TeletextDesignDocumentBudget,
        source: Option<&TeletextGuideSourceFence>,
    ) -> Result<TeletextSavedGuideInputs, TeletextDesignDocumentError> {
        self.restore_for_contracts(
            contract_presence(selection.bindings.iter().map(|binding| binding.contract)),
            selection.channel_id,
            generation,
            budget,
            source,
        )
    }

    pub(super) fn restore_for_contracts(
        self,
        contracts: [bool; 3],
        output_channel: i64,
        generation: &str,
        budget: TeletextDesignDocumentBudget,
        source: Option<&TeletextGuideSourceFence>,
    ) -> Result<TeletextSavedGuideInputs, TeletextDesignDocumentError> {
        if self.input_version != INPUT_VERSION {
            return Err(failure(TeletextDesignDocumentFailure::GuideInputs));
        }
        // The parent preflight already admitted all context, including requests,
        // before allocating these strings; validate their wire integrity here.
        let request = validate(
            contracts,
            generation,
            [
                self.v1.0.as_deref(),
                self.v2.0.as_deref(),
                self.v3.0.as_deref(),
            ],
            0,
            budget,
        )?;
        if let Some(source) = source {
            super::source_fence::associate(source, request.as_ref(), output_channel)?;
        }
        Ok(TeletextSavedGuideInputs {
            v1: self.v1.0.map(String::into_bytes),
            v2: self.v2.0.map(String::into_bytes),
            v3: self.v3.0.map(String::into_bytes),
            has_guide_channels: request.is_some_and(|value| !value.channels.is_empty()),
        })
    }
}

#[derive(Serialize)]
pub(super) struct BorrowedGuideInputs<'a> {
    input_version: u16,
    v1: Option<&'a str>,
    v2: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    v3: Option<&'a str>,
}

pub(super) fn borrow<'a>(
    requests: &'a TeletextChannelRequestTemplates,
    selection: &TeletextChannelSelectionSnapshot,
    generation: &str,
    context_bytes: usize,
    budget: TeletextDesignDocumentBudget,
    source: Option<&TeletextGuideSourceFence>,
) -> Result<BorrowedGuideInputs<'a>, TeletextDesignDocumentError> {
    borrow_for_contracts(
        requests,
        contract_presence(selection.bindings.iter().map(|binding| binding.contract)),
        selection.channel_id,
        generation,
        context_bytes,
        budget,
        source,
    )
}

pub(super) fn contract_presence(
    contracts: impl IntoIterator<Item = TeletextPageContract>,
) -> [bool; 3] {
    let mut selected = [false; 3];
    for contract in contracts {
        let index = match contract {
            TeletextPageContract::V1 => 0,
            TeletextPageContract::V2 => 1,
            TeletextPageContract::V3 => 2,
        };
        selected[index] = true;
    }
    selected
}

pub(super) fn borrow_for_contracts<'a>(
    requests: &'a TeletextChannelRequestTemplates,
    contracts: [bool; 3],
    output_channel: i64,
    generation: &str,
    context_bytes: usize,
    budget: TeletextDesignDocumentBudget,
    source: Option<&TeletextGuideSourceFence>,
) -> Result<BorrowedGuideInputs<'a>, TeletextDesignDocumentError> {
    let text = |contract| {
        requests
            .request(contract)
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| failure(TeletextDesignDocumentFailure::GuideInputs))
    };
    let v1 = text(TeletextPageContract::V1)?;
    let v2 = text(TeletextPageContract::V2)?;
    let v3 = text(TeletextPageContract::V3)?;
    let request = validate(contracts, generation, [v1, v2, v3], context_bytes, budget)?;
    if let Some(source) = source {
        super::source_fence::associate(source, request.as_ref(), output_channel)?;
    }
    Ok(BorrowedGuideInputs {
        input_version: INPUT_VERSION,
        v1,
        v2,
        v3,
    })
}

fn validate(
    selected_contracts: [bool; 3],
    generation: &str,
    requests: [Option<&str>; 3],
    mut context_bytes: usize,
    budget: TeletextDesignDocumentBudget,
) -> Result<Option<TeletextPagesRequest>, TeletextDesignDocumentError> {
    let inputs = [
        (TeletextPageContract::V1, requests[0]),
        (TeletextPageContract::V2, requests[1]),
        (TeletextPageContract::V3, requests[2]),
    ];
    for (index, (_, input)) in inputs.iter().enumerate() {
        let selected = selected_contracts[index];
        if selected != input.is_some() {
            return Err(failure(TeletextDesignDocumentFailure::GuideInputs));
        }
        if let Some(input) = input {
            limit(input.len(), MAX_TELETEXT_PAGES_INPUT_BYTES, "guide request")?;
            context_bytes = context_bytes
                .checked_add(input.len())
                .ok_or_else(|| failure(TeletextDesignDocumentFailure::Storage))?;
            limit(context_bytes, budget.max_context_bytes, "context")?;
        }
    }
    let mut canonical: Option<TeletextPagesRequest> = None;
    for (contract, input) in inputs {
        let Some(input) = input else { continue };
        let mut parsed =
            TeletextPagesRequest::from_json_for_schema(input.as_bytes(), contract.schema_version())
                .map_err(|_| failure(TeletextDesignDocumentFailure::GuideInputs))?;
        // The native invoker supplies this catalogue only to a qualified producer.
        // Historical shared request templates must never provide it.
        if parsed.generation != generation || parsed.jukebox_catalog.is_some() {
            return Err(failure(TeletextDesignDocumentFailure::GuideInputs));
        }
        if let Some(previous) = &canonical {
            // Compare all typed request fields except the deliberately selected
            // schema. Do not clone or reserialize either original byte buffer.
            parsed.schema_version = previous.schema_version;
            // The receiver assignments belong only to the v3 guide producer.
            // The exact v3 request bytes are retained above for replay.
            parsed.page_layout.clone_from(&previous.page_layout);
            if parsed != *previous {
                return Err(failure(TeletextDesignDocumentFailure::GuideInputs));
            }
        } else {
            canonical = Some(parsed);
        }
    }
    Ok(canonical)
}
