//! Management forms for collection and clip repeat intervals.
use super::{outcome, AppState, Form, Redirect, State, ViewerError};
use ersatzrs_infra::jukebox_cooldowns as policy;
use serde::Deserialize;

fn minutes(input: &str) -> Result<Option<u32>, ViewerError> {
    if input.is_empty() {
        return Ok(None);
    }
    ersatzrs_addon_contract::parse_jukebox_cooldown_minutes(input)
        .map(Some)
        .ok_or(ViewerError::Invalid("Invalid repeat interval"))
}

#[derive(Deserialize)]
pub(super) struct CollectionForm {
    #[serde(default)]
    dedicated: bool,
    collection_id: i64,
    generation: String,
    video_minutes: String,
    artist_minutes: String,
    expected_video_minutes: String,
    expected_artist_minutes: String,
}

pub(super) async fn save_collection(
    State(state): State<AppState>,
    Form(input): Form<CollectionForm>,
) -> Redirect {
    let result = async {
        let expected = (
            minutes(&input.expected_video_minutes)?,
            minutes(&input.expected_artist_minutes)?,
        );
        let desired = (
            minutes(&input.video_minutes)?,
            minutes(&input.artist_minutes)?,
        );
        policy::save_collection(
            &state.pool,
            input.collection_id,
            &input.generation,
            expected,
            desired,
        )
        .await
    }
    .await;
    Redirect::to(&format!(
        "/collections/jukebox?collection_id={}&cooldown_result={}{}#collection-cooldowns",
        input.collection_id,
        outcome(result),
        if input.dedicated { "&tab=wait" } else { "" }
    ))
}

#[derive(Deserialize)]
pub(super) struct ItemForm {
    collection_id: i64,
    generation: String,
    media_id: i64,
    video_minutes: String,
    expected_video_minutes: String,
}

pub(super) async fn save_item(
    State(state): State<AppState>,
    Form(input): Form<ItemForm>,
) -> Redirect {
    let result = async {
        policy::save_item(
            &state.pool,
            input.collection_id,
            &input.generation,
            input.media_id,
            minutes(&input.expected_video_minutes)?,
            minutes(&input.video_minutes)?,
        )
        .await
    }
    .await;
    Redirect::to(&format!(
        "/collections/jukebox?collection_id={}&clip={}&cooldown_result={}#item-cooldown",
        input.collection_id,
        input.media_id,
        outcome(result)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jukebox_cooldown_form_preserves_inheritance_zero_and_range() {
        assert_eq!(minutes("").unwrap(), None);
        assert_eq!(minutes("0").unwrap(), Some(0));
        assert_eq!(minutes("120").unwrap(), Some(120));
        assert_eq!(minutes("2147483647").unwrap(), Some(policy::MAX_MINUTES));
        for invalid in ["-1", "1.5", "1e2", "2147483648", "invalid"] {
            assert!(minutes(invalid).is_err());
        }
    }
}
