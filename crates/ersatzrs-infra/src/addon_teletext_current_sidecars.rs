//! Bind file discovery to the active guide segment of the output channel.
use crate::db::DbPool;
use ersatzrs_addon_contract::{TeletextCurrentSidecars, TeletextPagesRequest};
fn exactly_one<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let item = matches.next()?;
    matches.next().is_none().then_some(item)
}

fn current_id(guide: &TeletextPagesRequest, output: i64) -> Option<i64> {
    let channel = exactly_one(guide.channels.iter().filter(|ch| ch.id == output))?;
    if channel.context.ambiguous {
        return None;
    }
    let current = channel.context.current?;
    let at = guide.captured_at;
    let programme = exactly_one(
        channel
            .programmes
            .iter()
            .filter(|p| p.start <= at && at < p.stop),
    )?;
    if programme.identity != current {
        return None;
    }
    exactly_one(
        programme
            .segments
            .iter()
            .filter(|s| s.start <= at && at < s.finish),
    )?
    .media_item_id
    .filter(|id| *id > 0)
}

pub(super) async fn resolve(
    pool: &DbPool,
    guide: &TeletextPagesRequest,
    channel_id: i64,
    suffixes: &str,
) -> Result<Option<TeletextCurrentSidecars>, sqlx::Error> {
    let Some(media_item_id) = current_id(guide, channel_id) else {
        return Ok(None);
    };
    let paths = crate::addon_sidecars::discover(pool, media_item_id, suffixes).await?;
    Ok(Some(TeletextCurrentSidecars {
        channel_id,
        media_item_id,
        paths,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn current_sidecars_use_the_bound_channels_exact_segment() {
        let start = "2026-01-01T10:00:00Z";
        let edge = "2026-01-01T10:30:00Z";
        let stop = "2026-01-01T11:00:00Z";
        let identity = json!({"playout_id":1,"first_item_id":2});
        let segment = |id, from, to| {
            json!({"item_id":id, "media_item_id":id, "start":from,
            "finish":to,"in_point_milliseconds":0,"out_point_milliseconds":1_800_000})
        };
        let programme = json!({"identity":identity,"start":start,"stop":stop,"title":"Same title",
            "custom_title":null,"sub_title":null,"description":null,
            "segments":[segment(70,start,edge),segment(71,edge,stop)]});
        let channel = |id| {
            json!({"id":id,"number":"1","name":"Example","programmes":[programme],
            "context":{"current":identity,"next":null,"continuing":null,"later_today":[],"ambiguous":false}})
        };
        let mut guide: TeletextPagesRequest = serde_json::from_value(json!({"schema_version":3,"generation":"g",
            "locale":"en-US","timezone":"UTC","captured_at":edge,"window":{"start":start,"finish":stop},
            "channels":[channel(1),channel(19)]})).unwrap();
        assert_eq!(current_id(&guide, 19), Some(71));
        assert_eq!(current_id(&guide, 20), None);
        guide.channels[1].context.ambiguous = true;
        assert_eq!(current_id(&guide, 19), None);
        guide.channels[1].context.ambiguous = false;
        guide.channels[1].programmes[0].segments[0].finish = guide.channels[1].programmes[0].stop;
        assert_eq!(current_id(&guide, 19), None);
        guide.channels[1].programmes.clear();
        assert_eq!(current_id(&guide, 19), None);
    }
}
