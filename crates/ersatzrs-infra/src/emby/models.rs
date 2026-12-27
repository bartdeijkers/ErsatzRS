use super::{DateTime, Deserialize, Utc};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyLibraryResponse {
    #[serde(alias = "name")]
    pub(super) name: String,
    #[serde(alias = "collectionType")]
    pub(super) collection_type: Option<String>,
    #[serde(alias = "itemId")]
    pub(super) item_id: String,
    #[serde(alias = "libraryOptions")]
    pub(super) library_options: Option<EmbyLibraryOptionsResponse>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyLibraryOptionsResponse {
    #[serde(default, alias = "pathInfos")]
    pub(super) path_infos: Vec<EmbyPathInfoResponse>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyPathInfoResponse {
    #[serde(alias = "path")]
    pub(super) path: Option<String>,
    #[serde(alias = "networkPath")]
    pub(super) network_path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyLibraryItemsResponse {
    #[serde(default, alias = "items")]
    pub(super) items: Vec<EmbyLibraryItemResponse>,
    #[serde(
        rename = "TotalRecordCount",
        alias = "totalRecordCount",
        deserialize_with = "crate::provider_numbers::count"
    )]
    pub(super) total_record_count: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyLibraryItemResponse {
    #[serde(alias = "name")]
    pub(super) name: Option<String>,
    #[serde(alias = "id")]
    pub(super) id: Option<String>,
    #[serde(alias = "etag")]
    pub(super) etag: Option<String>,
    #[serde(alias = "seasonId")]
    pub(super) season_id: Option<String>,
    #[serde(alias = "path")]
    pub(super) path: Option<String>,
    #[serde(alias = "officialRating")]
    pub(super) official_rating: Option<String>,
    #[serde(default, alias = "dateCreated")]
    pub(super) date_created: Option<DateTime<Utc>>,
    #[serde(default, alias = "runTimeTicks")]
    pub(super) run_time_ticks: i64,
    #[serde(
        default,
        alias = "productionYear",
        deserialize_with = "crate::provider_numbers::year"
    )]
    pub(super) production_year: Option<i32>,
    #[serde(default, alias = "providerIds")]
    pub(super) provider_ids: EmbyProviderIdsResponse,
    #[serde(default, alias = "premiereDate")]
    pub(super) premiere_date: Option<DateTime<Utc>>,
    #[serde(alias = "locationType")]
    pub(super) location_type: Option<String>,
    #[serde(alias = "overview")]
    pub(super) overview: Option<String>,
    #[serde(default, alias = "taglines")]
    pub(super) taglines: Vec<String>,
    #[serde(default, alias = "imageTags")]
    pub(super) image_tags: EmbyImageTagsResponse,
    #[serde(default, alias = "backdropImageTags")]
    pub(super) backdrop_image_tags: Vec<String>,
    #[serde(rename = "Type", alias = "type")]
    pub(super) item_type: Option<String>,
    #[serde(alias = "indexNumber")]
    pub(super) index_number: Option<i32>,
    #[serde(default, alias = "chapters")]
    pub(super) chapters: Vec<EmbyChapterResponse>,
    #[serde(default, alias = "genres")]
    pub(super) genres: Vec<String>,
    #[serde(default, alias = "tagItems")]
    pub(super) tag_items: Vec<EmbyNameRefResponse>,
    #[serde(default, alias = "studios")]
    pub(super) studios: Vec<EmbyNameRefResponse>,
    #[serde(default, alias = "people")]
    pub(super) people: Vec<EmbyPersonResponse>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyProviderIdsResponse {
    #[serde(alias = "imdb")]
    pub(super) imdb: Option<String>,
    #[serde(alias = "tmdb")]
    pub(super) tmdb: Option<String>,
    #[serde(alias = "tvdb")]
    pub(super) tvdb: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyImageTagsResponse {
    #[serde(alias = "primary")]
    pub(super) primary: Option<String>,
    #[serde(alias = "thumb")]
    pub(super) thumb: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyNameRefResponse {
    #[serde(alias = "name")]
    pub(super) name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyPersonResponse {
    #[serde(alias = "name")]
    pub(super) name: Option<String>,
    #[serde(alias = "role")]
    pub(super) role: Option<String>,
    #[serde(rename = "Type", alias = "type")]
    pub(super) person_type: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyPlaybackInfoResponse {
    #[serde(default)]
    pub(super) media_sources: Vec<EmbyMediaSourceResponse>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyMediaSourceResponse {
    pub(super) id: Option<String>,
    pub(super) path: Option<String>,
    #[serde(default)]
    pub(super) run_time_ticks: i64,
    #[serde(default)]
    pub(super) media_streams: Vec<EmbyMediaStreamResponse>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyMediaStreamResponse {
    #[serde(rename = "Type")]
    pub(super) stream_type: Option<String>,
    pub(super) codec: Option<String>,
    pub(super) profile: Option<String>,
    pub(super) language: Option<String>,
    pub(super) height: Option<i32>,
    pub(super) width: Option<i32>,
    #[serde(
        default,
        deserialize_with = "crate::media_server::deserialize_present_stream_index"
    )]
    pub(super) index: Option<i32>,
    #[serde(default)]
    pub(super) is_default: bool,
    #[serde(default)]
    pub(super) is_forced: bool,
    #[serde(default)]
    pub(super) is_external: bool,
    pub(super) aspect_ratio: Option<String>,
    pub(super) channels: Option<i32>,
    pub(super) real_frame_rate: Option<f64>,
    pub(super) title: Option<String>,
    pub(super) pixel_format: Option<String>,
    pub(super) color_range: Option<String>,
    pub(super) color_space: Option<String>,
    pub(super) color_transfer: Option<String>,
    pub(super) color_primaries: Option<String>,
    pub(super) rotation: Option<i32>,
    pub(super) bit_depth: Option<i32>,
    pub(super) video_range_type: Option<String>,
    pub(super) extended_video_type: Option<String>,
    pub(super) extended_video_sub_type: Option<String>,
    pub(super) dv_profile: Option<i32>,
    pub(super) dv_bl_signal_compatibility_id: Option<i32>,
    pub(super) bl_present_flag: Option<i32>,
    pub(super) el_present_flag: Option<i32>,
    pub(super) rpu_present_flag: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct EmbyChapterResponse {
    #[serde(default, alias = "startPositionTicks")]
    pub(super) start_position_ticks: i64,
    #[serde(alias = "name")]
    pub(super) name: Option<String>,
}

#[cfg(test)]
mod quoted_numbers {
    use super::EmbyLibraryItemsResponse as Page;

    #[test]
    fn refit_library_page_accepts_quoted_numbers_and_preserves_movie_identity() {
        let page: Page = serde_json::from_str(
            r#"{"items":[{"name":"Movie","productionYear":"2001","runTimeTicks":123}],"totalRecordCount":"1"}"#,
        ).unwrap();
        assert_eq!(page.total_record_count, 1);
        assert_eq!(page.items.len(), 1);
        let item = &page.items[0];
        assert_eq!(item.name.as_deref(), Some("Movie"));
        assert_eq!(item.production_year, Some(2001));
        assert_eq!(item.run_time_ticks, 123);

        let page: Page = serde_json::from_str(
            r#"{"items":[{"id":"movie","name":"Movie","type":"Movie","locationType":"FileSystem","path":"movie.mkv","productionYear":"2001","runTimeTicks":123}],"totalRecordCount":"1"}"#,
        ).unwrap();
        let movie = super::super::projection::project_movie(page.items.into_iter().next().unwrap())
            .unwrap();
        assert_eq!(movie.item_id, "movie");
        assert_eq!(movie.year, Some(2001));
    }

    #[test]
    fn numeric_and_absent_years_survive_but_bad_numbers_fail_the_page() {
        let page: Page = serde_json::from_str(
            r#"{"Items":[{"ProductionYear":2001},{"ProductionYear":null},{}],"TotalRecordCount":3}"#,
        ).unwrap();
        assert_eq!(page.total_record_count, 3);
        assert_eq!(
            page.items
                .iter()
                .map(|item| item.production_year)
                .collect::<Vec<_>>(),
            [Some(2001), None, None]
        );
        for invalid in [r#""2147483648""#, r#""2001.5""#, r#""""#, "true", "1.5"] {
            let count = format!(r#"{{"TotalRecordCount":{invalid}}}"#);
            let year =
                format!(r#"{{"Items":[{{"ProductionYear":{invalid}}}],"TotalRecordCount":1}}"#);
            assert!(serde_json::from_str::<Page>(&count).is_err());
            assert!(serde_json::from_str::<Page>(&year).is_err());
        }
    }
}
