use crate::repositories::SqlxResultExt as _;
use async_trait::async_trait;
use ersatzrs_core::repositories::{
    LibraryPreferenceAdmin, LocalLibraryAdmin, LocalLibraryAdminRow, LocalLibraryPathAdmin,
    ManagedAddonMediaSourceAdminRow, MediaSourceRepository, PathReplacementAdmin,
    PlexArtworkConnectionAdmin, RemoteConnectionAdmin, RemoteMediaSourceKind, RemoteServerInfo,
    RemoteSourceAdminRow, RepositoryError, Result,
};
use ersatzrs_domain::{
    EmbyConnection, EmbyMediaSource, EmbyPathReplacement, EntityId, JellyfinConnection,
    JellyfinMediaSource, JellyfinPathReplacement, MediaSource, MediaSourceKind, PlexConnection,
    PlexMediaSource, PlexPathReplacement,
};
use sqlx::{Pool, Row};

use super::common::upsert_sql;
use super::common::{
    decode_bool_column, decode_optional_datetime, encode_optional_datetime, not_found,
};

#[derive(Clone)]
pub struct SqliteMediaSourceRepository(pub Pool<crate::db::Db>);

#[async_trait]
#[allow(clippy::too_many_lines)]
impl MediaSourceRepository for SqliteMediaSourceRepository {
    async fn get_plex(&self, id: EntityId) -> Result<PlexMediaSource> {
        let base = fetch_base_source(&self.0, id, MediaSourceKind::Plex).await?;
        let row = sqlx::query(
            r#"SELECT "ServerName", "ClientIdentifier", "MissingSince" FROM "PlexMediaSource" WHERE "Id" = ?"#,
        )
        .bind(id)
        .fetch_one(&self.0)
        .await
        .map_err(|error| not_found("plex media source", id, error))?;

        let connection_rows = sqlx::query(
            r#"SELECT "Id", "IsActive", "Uri", "PlexMediaSourceId"
             FROM "PlexConnection"
             WHERE "PlexMediaSourceId" = ?
             ORDER BY "Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;

        let replacement_rows = sqlx::query(
            r#"SELECT "Id", "PlexMediaSourceId", "PlexPath", "LocalPath"
             FROM "PlexPathReplacement"
             WHERE "PlexMediaSourceId" = ?
             ORDER BY "Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;

        Ok(PlexMediaSource {
            media_source: base,
            server_name: row.try_get("ServerName").repository()?,
            machine_identifier: row.try_get("ClientIdentifier").repository()?,
            missing_since: decode_optional_datetime(
                "plex media source missing_since",
                row.try_get("MissingSince").repository()?,
            )?,
            connections: connection_rows
                .iter()
                .map(|connection| PlexConnection {
                    id: connection.try_get("Id").unwrap_or_default(),
                    is_active: connection.try_get("IsActive").unwrap_or(false),
                    uri: connection.try_get("Uri").unwrap_or_default(),
                    plex_media_source_id: connection
                        .try_get("PlexMediaSourceId")
                        .unwrap_or_default(),
                })
                .collect(),
            path_replacements: replacement_rows
                .iter()
                .map(|replacement| PlexPathReplacement {
                    id: replacement.try_get("Id").unwrap_or_default(),
                    plex_media_source_id: replacement
                        .try_get("PlexMediaSourceId")
                        .unwrap_or_default(),
                    path: replacement.try_get("PlexPath").unwrap_or_default(),
                    replacement_path: replacement.try_get("LocalPath").unwrap_or_default(),
                })
                .collect(),
        })
    }

    async fn get_jellyfin(&self, id: EntityId) -> Result<JellyfinMediaSource> {
        let base = fetch_base_source(&self.0, id, MediaSourceKind::Jellyfin).await?;
        let row = sqlx::query(
            r#"SELECT "ServerName", "OperatingSystem", "LastCollectionsScan"
             FROM "JellyfinMediaSource"
             WHERE "Id" = ?"#,
        )
        .bind(id)
        .fetch_one(&self.0)
        .await
        .map_err(|error| not_found("jellyfin media source", id, error))?;

        let connection_rows = sqlx::query(
            r#"SELECT "Id", "Address", "JellyfinMediaSourceId"
             FROM "JellyfinConnection"
             WHERE "JellyfinMediaSourceId" = ?
             ORDER BY "Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;

        let replacement_rows = sqlx::query(
            r#"SELECT "Id", "JellyfinMediaSourceId", "JellyfinPath", "LocalPath"
             FROM "JellyfinPathReplacement"
             WHERE "JellyfinMediaSourceId" = ?
             ORDER BY "Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;

        Ok(JellyfinMediaSource {
            media_source: base,
            server_name: row.try_get("ServerName").repository()?,
            operating_system: row.try_get("OperatingSystem").repository()?,
            connections: connection_rows
                .iter()
                .map(|connection| JellyfinConnection {
                    id: connection.try_get("Id").unwrap_or_default(),
                    address: connection.try_get("Address").unwrap_or_default(),
                    jellyfin_media_source_id: connection
                        .try_get("JellyfinMediaSourceId")
                        .unwrap_or_default(),
                })
                .collect(),
            path_replacements: replacement_rows
                .iter()
                .map(|replacement| JellyfinPathReplacement {
                    id: replacement.try_get("Id").unwrap_or_default(),
                    jellyfin_media_source_id: replacement
                        .try_get("JellyfinMediaSourceId")
                        .unwrap_or_default(),
                    path: replacement.try_get("JellyfinPath").unwrap_or_default(),
                    replacement_path: replacement.try_get("LocalPath").unwrap_or_default(),
                })
                .collect(),
            last_collections_scan: decode_optional_datetime(
                "jellyfin media source last_collections_scan",
                row.try_get("LastCollectionsScan").repository()?,
            )?,
        })
    }

    async fn get_emby(&self, id: EntityId) -> Result<EmbyMediaSource> {
        let base = fetch_base_source(&self.0, id, MediaSourceKind::Emby).await?;
        let row = sqlx::query(
            r#"SELECT "ServerName", "OperatingSystem", "LastCollectionsScan"
             FROM "EmbyMediaSource"
             WHERE "Id" = ?"#,
        )
        .bind(id)
        .fetch_one(&self.0)
        .await
        .map_err(|error| not_found("emby media source", id, error))?;

        let connection_rows = sqlx::query(
            r#"SELECT "Id", "Address", "EmbyMediaSourceId"
             FROM "EmbyConnection"
             WHERE "EmbyMediaSourceId" = ?
             ORDER BY "Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;

        let replacement_rows = sqlx::query(
            r#"SELECT "Id", "EmbyMediaSourceId", "EmbyPath", "LocalPath"
             FROM "EmbyPathReplacement"
             WHERE "EmbyMediaSourceId" = ?
             ORDER BY "Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?;

        Ok(EmbyMediaSource {
            media_source: base,
            server_name: row.try_get("ServerName").repository()?,
            operating_system: row.try_get("OperatingSystem").repository()?,
            connections: connection_rows
                .iter()
                .map(|connection| EmbyConnection {
                    id: connection.try_get("Id").unwrap_or_default(),
                    address: connection.try_get("Address").unwrap_or_default(),
                    emby_media_source_id: connection
                        .try_get("EmbyMediaSourceId")
                        .unwrap_or_default(),
                })
                .collect(),
            path_replacements: replacement_rows
                .iter()
                .map(|replacement| EmbyPathReplacement {
                    id: replacement.try_get("Id").unwrap_or_default(),
                    emby_media_source_id: replacement
                        .try_get("EmbyMediaSourceId")
                        .unwrap_or_default(),
                    path: replacement.try_get("EmbyPath").unwrap_or_default(),
                    replacement_path: replacement.try_get("LocalPath").unwrap_or_default(),
                })
                .collect(),
            last_collections_scan: decode_optional_datetime(
                "emby media source last_collections_scan",
                row.try_get("LastCollectionsScan").repository()?,
            )?,
        })
    }

    async fn list_all(&self) -> Result<Vec<MediaSource>> {
        // MediaSource table only has "Id". Build a synthetic list from all sub-type tables.
        let plex_ids = sqlx::query_scalar::<_, EntityId>(
            r#"SELECT "Id" FROM "PlexMediaSource" ORDER BY "Id""#,
        )
        .fetch_all(&self.0)
        .await
        .repository()?;
        let jellyfin_ids = sqlx::query_scalar::<_, EntityId>(
            r#"SELECT "Id" FROM "JellyfinMediaSource" ORDER BY "Id""#,
        )
        .fetch_all(&self.0)
        .await
        .repository()?;
        let emby_ids = sqlx::query_scalar::<_, EntityId>(
            r#"SELECT "Id" FROM "EmbyMediaSource" ORDER BY "Id""#,
        )
        .fetch_all(&self.0)
        .await
        .repository()?;
        let local_ids = sqlx::query_scalar::<_, EntityId>(
            r#"SELECT "Id" FROM "LocalMediaSource" ORDER BY "Id""#,
        )
        .fetch_all(&self.0)
        .await
        .repository()?;

        let mut sources = Vec::new();
        for id in plex_ids {
            sources.push(MediaSource {
                id,
                name: String::new(),
                kind: MediaSourceKind::Plex,
                last_scan: None,
            });
        }
        for id in jellyfin_ids {
            sources.push(MediaSource {
                id,
                name: String::new(),
                kind: MediaSourceKind::Jellyfin,
                last_scan: None,
            });
        }
        for id in emby_ids {
            sources.push(MediaSource {
                id,
                name: String::new(),
                kind: MediaSourceKind::Emby,
                last_scan: None,
            });
        }
        for id in local_ids {
            sources.push(MediaSource {
                id,
                name: String::new(),
                kind: MediaSourceKind::Local,
                last_scan: None,
            });
        }
        sources.sort_by_key(|s| s.id);
        Ok(sources)
    }

    async fn upsert_plex(&self, source: &PlexMediaSource) -> Result<()> {
        upsert_source(&self.0, &source.media_source, source).await
    }

    async fn upsert_jellyfin(&self, source: &JellyfinMediaSource) -> Result<()> {
        upsert_source(&self.0, &source.media_source, source).await
    }

    async fn upsert_emby(&self, source: &EmbyMediaSource) -> Result<()> {
        upsert_source(&self.0, &source.media_source, source).await
    }

    async fn plex_artwork_connection_admin(
        &self,
        source_id: EntityId,
    ) -> Result<Option<PlexArtworkConnectionAdmin>> {
        let row = sqlx::query(
            r#"SELECT "pc"."Uri", "pms"."ClientIdentifier"
               FROM "PlexConnection" AS "pc"
               JOIN "PlexMediaSource" AS "pms"
                 ON "pms"."Id" = "pc"."PlexMediaSourceId"
               WHERE "pc"."PlexMediaSourceId" = ? AND "pc"."IsActive" = 1
                 AND "pc"."Uri" IS NOT NULL
               ORDER BY "pc"."Id"
               LIMIT 1"#,
        )
        .bind(source_id)
        .fetch_optional(&self.0)
        .await
        .repository()?;
        let Some(row) = row else {
            return Ok(None);
        };
        let address: String = row.try_get("Uri").repository()?;
        let client_identifier: String = row.try_get("ClientIdentifier").repository()?;
        let token = sqlx::query_scalar::<_, String>(
            r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ? AND "Value" <> ''"#,
        )
        .bind(format!("plex.server_auth_token.{client_identifier}"))
        .fetch_optional(&self.0)
        .await
        .repository()?;
        Ok(token.map(|token| PlexArtworkConnectionAdmin { address, token }))
    }

    async fn first_jellyfin_address_admin(&self) -> Result<Option<String>> {
        sqlx::query_scalar::<_, Option<String>>(
            r#"SELECT "Address" FROM "JellyfinConnection" ORDER BY "Id" LIMIT 1"#,
        )
        .fetch_optional(&self.0)
        .await
        .repository()
        .map(Option::flatten)
    }

    async fn first_emby_address_admin(&self) -> Result<Option<String>> {
        sqlx::query_scalar::<_, Option<String>>(
            r#"SELECT "Address" FROM "EmbyConnection" ORDER BY "Id" LIMIT 1"#,
        )
        .fetch_optional(&self.0)
        .await
        .repository()
        .map(Option::flatten)
    }

    async fn list_local_libraries_admin(&self) -> Result<Vec<LocalLibraryAdminRow>> {
        let rows = sqlx::query(
            r#"SELECT l."Id", l."Name", l."MediaKind", COUNT(lp."Id") AS "PathCount",
                      CASE WHEN aml."LibraryId" IS NULL THEN 0 ELSE 1 END AS "ManagedByAddon"
               FROM "Library" l
               JOIN "LocalLibrary" ll ON ll."Id" = l."Id"
               LEFT JOIN "LibraryPath" lp ON lp."LibraryId" = l."Id"
               LEFT JOIN "AddonMediaListLibrary" aml ON aml."LibraryId" = l."Id"
               GROUP BY l."Id", l."Name", l."MediaKind", aml."LibraryId"
               ORDER BY l."Name""#,
        )
        .fetch_all(&self.0)
        .await
        .repository()?;
        rows.iter()
            .map(|row| {
                let path_count: i64 = row.try_get("PathCount").repository()?;
                Ok(LocalLibraryAdminRow {
                    id: row.try_get("Id").repository()?,
                    name: row.try_get("Name").repository()?,
                    media_kind: row.try_get("MediaKind").repository()?,
                    path_count: u64::try_from(path_count).map_err(|error| {
                        RepositoryError::Decode {
                            kind: "local library path count",
                            value: error.to_string(),
                        }
                    })?,
                    managed_by_addon: decode_bool_column(row, "ManagedByAddon")?,
                })
            })
            .collect()
    }

    async fn list_managed_addon_media_sources_admin(
        &self,
    ) -> Result<Vec<ManagedAddonMediaSourceAdminRow>> {
        let rows = sqlx::query(
            r#"SELECT "AddonId", "Name", "RootPath"
               FROM "AddonMediaSource" ORDER BY "Name", "AddonId""#,
        )
        .fetch_all(&self.0)
        .await
        .repository()?;
        rows.iter()
            .map(|row| {
                Ok(ManagedAddonMediaSourceAdminRow {
                    addon_id: row.try_get("AddonId").repository()?,
                    name: row.try_get("Name").repository()?,
                    root_path: row.try_get("RootPath").repository()?,
                })
            })
            .collect()
    }

    async fn get_local_library_admin(&self, id: EntityId) -> Result<Option<LocalLibraryAdmin>> {
        let row = sqlx::query(
            r#"SELECT l."Id", l."Name", l."MediaKind"
               FROM "Library" l
               JOIN "LocalLibrary" ll ON ll."Id" = l."Id"
               WHERE l."Id" = ?"#,
        )
        .bind(id)
        .fetch_optional(&self.0)
        .await
        .repository()?;
        let Some(row) = row else {
            return Ok(None);
        };
        let paths = sqlx::query(
            r#"SELECT "Id", COALESCE("Path", '') AS "Path"
               FROM "LibraryPath" WHERE "LibraryId" = ? ORDER BY "Id""#,
        )
        .bind(id)
        .fetch_all(&self.0)
        .await
        .repository()?
        .iter()
        .map(|path| {
            Ok(LocalLibraryPathAdmin {
                id: path.try_get("Id").repository()?,
                path: path.try_get("Path").repository()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
        Ok(Some(LocalLibraryAdmin {
            id: row.try_get("Id").repository()?,
            name: row.try_get("Name").repository()?,
            media_kind: row.try_get("MediaKind").repository()?,
            paths,
        }))
    }

    async fn save_local_library_admin(&self, library: &LocalLibraryAdmin) -> Result<EntityId> {
        for path in &library.paths {
            if !ersatzrs_core::local_library_paths::is_fully_qualified(&path.path) {
                return Err(RepositoryError::Validation {
                    field: "library_path_absolute",
                    message: path.path.clone(),
                });
            }
            if !tokio::fs::metadata(&path.path)
                .await
                .is_ok_and(|metadata| metadata.is_dir())
            {
                return Err(RepositoryError::Validation {
                    field: "library_path_exists",
                    message: path.path.clone(),
                });
            }
        }
        if library.id != 0 {
            let managed: i64 = sqlx::query_scalar(
                r#"SELECT COUNT(*) FROM "AddonMediaListLibrary" WHERE "LibraryId" = ?"#,
            )
            .bind(library.id)
            .fetch_one(&self.0)
            .await
            .repository()?;
            if managed > 0 {
                return Err(RepositoryError::Conflict(
                    "managed add-on libraries must be changed through Add-on Lists".to_owned(),
                ));
            }
        }
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        // Validate conflicts under the same write lock as persistence. Concurrent
        // saves must not both acquire overlapping library roots.
        let other_paths = sqlx::query(
            r#"SELECT library."MediaKind", path."Path"
               FROM "LibraryPath" path
               JOIN "Library" library ON library."Id" = path."LibraryId"
               JOIN "LocalLibrary" local ON local."Id" = library."Id"
               WHERE library."Id" <> ?"#,
        )
        .bind(library.id)
        .fetch_all(&mut *tx)
        .await
        .repository()?;
        for path in &library.paths {
            for other in &other_paths {
                let kind = other.try_get("MediaKind").repository()?;
                let existing: String = other.try_get("Path").repository()?;
                if ersatzrs_core::local_library_paths::conflicts(
                    library.media_kind,
                    &path.path,
                    kind,
                    &existing,
                ) {
                    return Err(RepositoryError::Validation {
                        field: "library_path_conflict",
                        message: path.path.clone(),
                    });
                }
            }
        }
        if library.id != 0 {
            let exists: bool =
                sqlx::query_scalar(r#"SELECT EXISTS(SELECT 1 FROM "LocalLibrary" WHERE "Id" = ?)"#)
                    .bind(library.id)
                    .fetch_one(&mut *tx)
                    .await
                    .repository()?;
            if !exists {
                return Err(RepositoryError::NotFound {
                    kind: "local library",
                    id: library.id,
                });
            }
        }

        let id = if library.id == 0 {
            let source = sqlx::query(r#"INSERT INTO "MediaSource" ("Id") VALUES (NULL)"#)
                .execute(&mut *tx)
                .await
                .repository()?;
            let source_id = crate::db::last_insert_id(source);
            sqlx::query(r#"INSERT INTO "LocalMediaSource" ("Id") VALUES (?)"#)
                .bind(source_id)
                .execute(&mut *tx)
                .await
                .repository()?;
            let inserted = sqlx::query(
                r#"INSERT INTO "Library" ("MediaSourceId", "MediaKind", "Name")
                   VALUES (?, ?, ?)"#,
            )
            .bind(source_id)
            .bind(library.media_kind)
            .bind(&library.name)
            .execute(&mut *tx)
            .await
            .repository()?;
            let id = crate::db::last_insert_id(inserted);
            sqlx::query(r#"INSERT INTO "LocalLibrary" ("Id") VALUES (?)"#)
                .bind(id)
                .execute(&mut *tx)
                .await
                .repository()?;
            id
        } else {
            sqlx::query(r#"UPDATE "Library" SET "Name" = ?, "MediaKind" = ? WHERE "Id" = ?"#)
                .bind(&library.name)
                .bind(library.media_kind)
                .bind(library.id)
                .execute(&mut *tx)
                .await
                .repository()?;
            library.id
        };
        let existing =
            sqlx::query(r#"SELECT "Id", "Path" FROM "LibraryPath" WHERE "LibraryId" = ?"#)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .repository()?;
        let mut retained = std::collections::HashSet::new();
        let mut seen = std::collections::HashSet::new();
        for path in &library.paths {
            let key = ersatzrs_core::local_library_paths::comparison_key(&path.path);
            if !seen.insert(key.clone()) {
                continue;
            }
            let mut matched = false;
            for row in &existing {
                let existing_path: String = row.try_get("Path").repository()?;
                if ersatzrs_core::local_library_paths::comparison_key(&existing_path) == key {
                    // Preserve every existing equivalent row: deleting a legacy
                    // duplicate here could discard its distinct scanned children.
                    let path_id = row.try_get::<i64, _>("Id").repository()?;
                    retained.insert(path_id);
                    if !ersatzrs_core::local_library_paths::is_fully_qualified(&existing_path) {
                        // An operator correcting a legacy relative spelling must
                        // not get the same invalid value back on the next edit.
                        sqlx::query(r#"UPDATE "LibraryPath" SET "Path" = ? WHERE "Id" = ? AND "LibraryId" = ?"#)
                            .bind(&path.path).bind(path_id).bind(id)
                            .execute(&mut *tx).await.repository()?;
                    }
                    matched = true;
                }
            }
            if !matched {
                sqlx::query(r#"INSERT INTO "LibraryPath" ("LibraryId", "Path") VALUES (?, ?)"#)
                    .bind(id)
                    .bind(&path.path)
                    .execute(&mut *tx)
                    .await
                    .repository()?;
            }
        }
        for row in existing {
            let path_id: i64 = row.try_get("Id").repository()?;
            if !retained.contains(&path_id) {
                release_library_path_restrictions(&mut tx, path_id).await?;
                sqlx::query(r#"DELETE FROM "LibraryPath" WHERE "Id" = ? AND "LibraryId" = ?"#)
                    .bind(path_id)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .repository()?;
            }
        }
        tx.commit().await.repository()?;
        Ok(id)
    }

    async fn delete_local_library_admin(&self, id: EntityId) -> Result<()> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        let managed: i64 = sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM "AddonMediaListLibrary" WHERE "LibraryId" = ?"#,
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .repository()?;
        if managed > 0 {
            return Err(RepositoryError::Conflict(
                "managed add-on libraries must be deleted through Add-on Lists".to_owned(),
            ));
        }
        let path_ids: Vec<i64> =
            sqlx::query_scalar(r#"SELECT "Id" FROM "LibraryPath" WHERE "LibraryId" = ?"#)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .repository()?;
        for path_id in path_ids {
            release_library_path_restrictions(&mut tx, path_id).await?;
        }
        sqlx::query(
            r#"DELETE FROM "MediaSource"
               WHERE "Id" = (SELECT "MediaSourceId" FROM "Library" WHERE "Id" = ?)"#,
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .repository()?;
        tx.commit().await.repository()
    }

    async fn list_remote_sources_admin(
        &self,
        kind: RemoteMediaSourceKind,
    ) -> Result<Vec<RemoteSourceAdminRow>> {
        let sql = match kind {
            RemoteMediaSourceKind::Jellyfin => {
                r#"SELECT source."Id",
                          COALESCE(source."ServerName", 'Jellyfin') AS "Name",
                          COALESCE((SELECT "Address" FROM "JellyfinConnection"
                            WHERE "JellyfinMediaSourceId" = source."Id"
                            ORDER BY "Id" LIMIT 1), '') AS "Address"
                   FROM "JellyfinMediaSource" source ORDER BY source."Id""#
            }
            RemoteMediaSourceKind::Emby => {
                r#"SELECT source."Id",
                          COALESCE(source."ServerName", 'Emby') AS "Name",
                          COALESCE((SELECT "Address" FROM "EmbyConnection"
                            WHERE "EmbyMediaSourceId" = source."Id"
                            ORDER BY "Id" LIMIT 1), '') AS "Address"
                   FROM "EmbyMediaSource" source ORDER BY source."Id""#
            }
            RemoteMediaSourceKind::Plex => {
                r#"SELECT source."Id", source."MissingSince",
                          COALESCE(source."ServerName", 'Plex') AS "Name",
                          COALESCE((SELECT "Uri" FROM "PlexConnection"
                            WHERE "PlexMediaSourceId" = source."Id" AND "IsActive" = 1
                            ORDER BY "Id" LIMIT 1), '') AS "Address"
                   FROM "PlexMediaSource" source ORDER BY source."Id""#
            }
        };
        let rows = sqlx::query(sql).fetch_all(&self.0).await.repository()?;
        rows.iter()
            .map(|row| {
                Ok(RemoteSourceAdminRow {
                    id: row.try_get("Id").repository()?,
                    name: row.try_get("Name").repository()?,
                    address: row.try_get("Address").repository()?,
                    missing_since: if kind == RemoteMediaSourceKind::Plex {
                        decode_optional_datetime(
                            "plex media source missing_since",
                            row.try_get("MissingSince").repository()?,
                        )?
                    } else {
                        None
                    },
                })
            })
            .collect()
    }

    async fn get_remote_connection_admin(
        &self,
        kind: RemoteMediaSourceKind,
    ) -> Result<Option<(RemoteConnectionAdmin, String)>> {
        // Read the address and credential from the same snapshot. Match the
        // scanner's precedence, including the single-server legacy fallback.
        let (provider, sql) = match kind {
            RemoteMediaSourceKind::Jellyfin => (
                "jellyfin",
                r#"SELECT source."Id", COUNT(*) OVER (),
                          COALESCE((SELECT "Address" FROM "JellyfinConnection"
                            WHERE "JellyfinMediaSourceId" = source."Id"
                            ORDER BY "Id" LIMIT 1), '')
                   FROM "JellyfinMediaSource" source ORDER BY source."Id" LIMIT 1"#,
            ),
            RemoteMediaSourceKind::Emby => (
                "emby",
                r#"SELECT source."Id", COUNT(*) OVER (),
                          COALESCE((SELECT "Address" FROM "EmbyConnection"
                            WHERE "EmbyMediaSourceId" = source."Id"
                            ORDER BY "Id" LIMIT 1), '')
                   FROM "EmbyMediaSource" source ORDER BY source."Id" LIMIT 1"#,
            ),
            RemoteMediaSourceKind::Plex => return Ok(None),
        };
        // Read-only transaction to keep source and credential selection consistent.
        let mut tx = self.0.begin().await.repository()?;
        let source: Option<(i64, i64, String)> = sqlx::query_as(sql)
            .fetch_optional(&mut *tx)
            .await
            .repository()?;
        let Some((source_id, count, address)) = source else {
            return Ok(None);
        };
        let mut keys = Vec::new();
        if kind == RemoteMediaSourceKind::Jellyfin {
            keys.push(format!("jellyfin.authorization_header.{address}"));
        }
        keys.push(format!("{provider}.api_key.{address}"));
        if count == 1 && !address.is_empty() {
            if kind == RemoteMediaSourceKind::Jellyfin {
                keys.push("jellyfin.current_authorization_header".to_owned());
            }
            keys.push(format!("{provider}.current_server_api_key"));
        }
        let mut credential = String::new();
        for key in keys {
            if let Some(value) = sqlx::query_scalar(
                r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ? AND "Value" <> ''"#,
            )
            .bind(key)
            .fetch_optional(&mut *tx)
            .await
            .repository()?
            {
                credential = value;
                break;
            }
        }
        tx.commit().await.repository()?;
        Ok(Some((
            RemoteConnectionAdmin { source_id, address },
            credential,
        )))
    }

    async fn save_remote_connection_admin(
        &self,
        connection: &RemoteConnectionAdmin,
        server: &RemoteServerInfo,
        api_key: &str,
    ) -> Result<EntityId> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        // The connection editor targets the first source. Reject stale forms before
        // replacing the current credential or creating a duplicate source.
        let (provider, source_query) = match server {
            RemoteServerInfo::Jellyfin { .. } => (
                "jellyfin",
                r#"SELECT MIN("Id"), COUNT(*) FROM "JellyfinMediaSource""#,
            ),
            RemoteServerInfo::Emby { .. } => (
                "emby",
                r#"SELECT MIN("Id"), COUNT(*) FROM "EmbyMediaSource""#,
            ),
        };
        let (current_id, count): (Option<i64>, i64) = sqlx::query_as(source_query)
            .fetch_one(&mut *tx)
            .await
            .repository()?;
        if current_id.unwrap_or_default() != connection.source_id {
            return Err(RepositoryError::Conflict(
                "The media source has changed".to_owned(),
            ));
        }
        let id = if let Some(id) = current_id {
            id
        } else {
            let inserted = sqlx::query(r#"INSERT INTO "MediaSource" DEFAULT VALUES"#)
                .execute(&mut *tx)
                .await
                .repository()?;
            crate::db::last_insert_id(inserted)
        };
        let (update, insert) = match server {
            RemoteServerInfo::Jellyfin {
                server_name,
                operating_system,
                libraries,
            } => {
                sqlx::query(
                    r#"INSERT INTO "JellyfinMediaSource" ("Id", "ServerName", "OperatingSystem")
                       VALUES (?, ?, ?) ON CONFLICT("Id") DO UPDATE SET
                       "ServerName" = excluded."ServerName", "OperatingSystem" = excluded."OperatingSystem""#,
                )
                .bind(id)
                .bind(server_name)
                .bind(operating_system)
                .execute(&mut *tx)
                .await
                .repository()?;
                crate::jellyfin::sync_jellyfin_libraries_in_tx(&mut tx, id, libraries).await?;
                (
                    r#"UPDATE "JellyfinConnection" SET "Address" = ?
                       WHERE "Id" = (SELECT MIN("Id") FROM "JellyfinConnection" WHERE "JellyfinMediaSourceId" = ?)"#,
                    r#"INSERT INTO "JellyfinConnection" ("Address", "JellyfinMediaSourceId") VALUES (?, ?)"#,
                )
            }
            RemoteServerInfo::Emby {
                server_name,
                operating_system,
                libraries,
            } => {
                sqlx::query(
                    r#"INSERT INTO "EmbyMediaSource" ("Id", "ServerName", "OperatingSystem")
                       VALUES (?, ?, ?) ON CONFLICT("Id") DO UPDATE SET
                       "ServerName" = excluded."ServerName", "OperatingSystem" = excluded."OperatingSystem""#,
                )
                .bind(id)
                .bind(server_name)
                .bind(operating_system)
                .execute(&mut *tx)
                .await
                .repository()?;
                crate::emby::sync_emby_libraries_in_tx(&mut tx, id, libraries).await?;
                (
                    r#"UPDATE "EmbyConnection" SET "Address" = ?
                       WHERE "Id" = (SELECT MIN("Id") FROM "EmbyConnection" WHERE "EmbyMediaSourceId" = ?)"#,
                    r#"INSERT INTO "EmbyConnection" ("Address", "EmbyMediaSourceId") VALUES (?, ?)"#,
                )
            }
        };
        let updated = sqlx::query(update)
            .bind(&connection.address)
            .bind(id)
            .execute(&mut *tx)
            .await
            .repository()?;
        if updated.rows_affected() == 0 {
            sqlx::query(insert)
                .bind(&connection.address)
                .bind(id)
                .execute(&mut *tx)
                .await
                .repository()?;
        }
        save_remote_api_key(&mut tx, provider, &connection.address, api_key, count > 1).await?;
        tx.commit().await.repository()?;
        Ok(id)
    }

    async fn delete_remote_source_admin(&self, id: EntityId) -> Result<()> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        // Never let a removed source's legacy credential fall back to another
        // server when it becomes the last remaining connection.
        sqlx::query(
            r#"DELETE FROM "ConfigElement"
               WHERE ("Key" IN ('jellyfin.current_server_api_key', 'jellyfin.current_authorization_header')
                      AND ?1 = (SELECT MIN("Id") FROM "JellyfinMediaSource"))
                  OR ("Key" = 'emby.current_server_api_key'
                      AND ?1 = (SELECT MIN("Id") FROM "EmbyMediaSource"))"#,
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .repository()?;
        sqlx::query(r#"DELETE FROM "MediaSource" WHERE "Id" = ?"#)
            .bind(id)
            .execute(&mut *tx)
            .await
            .repository()?;
        tx.commit().await.repository()
    }

    async fn delete_missing_plex_source_admin(&self, id: EntityId) -> Result<()> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        let scanning: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "ManagedLibraryOperation" operation
               JOIN "Library" library ON library."Id" = operation."LibraryId"
               WHERE library."MediaSourceId" = ? AND operation."State" = ?)"#,
        )
        .bind(id)
        .bind(super::common::encode_enum(
            ersatzrs_domain::ManagedLibraryOperationState::Running,
        ))
        .fetch_one(&mut *tx)
        .await
        .repository()?;
        if scanning {
            return Err(RepositoryError::unavailable(
                "Plex removal",
                "source scan is still running",
            ));
        }
        let identifier: Option<String> = sqlx::query_scalar(
            r#"SELECT "ClientIdentifier" FROM "PlexMediaSource"
               WHERE "Id" = ? AND "MissingSince" IS NOT NULL"#,
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .repository()?
        .ok_or_else(|| {
            RepositoryError::unavailable("Plex removal", "server is no longer missing")
        })?;
        if let Some(identifier) = identifier {
            sqlx::query(r#"DELETE FROM "ConfigElement" WHERE "Key" = ?"#)
                .bind(format!("plex.server_auth_token.{identifier}"))
                .execute(&mut *tx)
                .await
                .repository()?;
        }
        // Library/media rows cascade; search reads the live SQL projection.
        sqlx::query(r#"DELETE FROM "MediaSource" WHERE "Id" = ?"#)
            .bind(id)
            .execute(&mut *tx)
            .await
            .repository()?;
        tx.commit().await.repository()
    }

    async fn list_library_preferences_admin(
        &self,
        kind: RemoteMediaSourceKind,
        source_id: EntityId,
    ) -> Result<Vec<LibraryPreferenceAdmin>> {
        let sql = match kind {
            RemoteMediaSourceKind::Jellyfin => {
                r#"SELECT l."Id", COALESCE(l."Name", '') AS "Name", l."MediaKind",
                          provider."ShouldSyncItems"
                   FROM "Library" l JOIN "JellyfinLibrary" provider ON provider."Id" = l."Id"
                   WHERE l."MediaSourceId" = ? ORDER BY l."MediaKind", l."Name""#
            }
            RemoteMediaSourceKind::Emby => {
                r#"SELECT l."Id", COALESCE(l."Name", '') AS "Name", l."MediaKind",
                          provider."ShouldSyncItems"
                   FROM "Library" l JOIN "EmbyLibrary" provider ON provider."Id" = l."Id"
                   WHERE l."MediaSourceId" = ? ORDER BY l."MediaKind", l."Name""#
            }
            RemoteMediaSourceKind::Plex => {
                r#"SELECT l."Id", COALESCE(l."Name", '') AS "Name", l."MediaKind",
                          provider."ShouldSyncItems"
                   FROM "Library" l JOIN "PlexLibrary" provider ON provider."Id" = l."Id"
                   WHERE l."MediaSourceId" = ? ORDER BY l."MediaKind", l."Name""#
            }
        };
        let rows = sqlx::query(sql)
            .bind(source_id)
            .fetch_all(&self.0)
            .await
            .repository()?;
        rows.iter()
            .map(|row| {
                Ok(LibraryPreferenceAdmin {
                    id: row.try_get("Id").repository()?,
                    name: row.try_get("Name").repository()?,
                    media_kind: row.try_get("MediaKind").repository()?,
                    should_sync: row.try_get("ShouldSyncItems").repository()?,
                })
            })
            .collect()
    }

    async fn save_library_preferences_admin(
        &self,
        kind: RemoteMediaSourceKind,
        preferences: &[LibraryPreferenceAdmin],
    ) -> Result<()> {
        let sql = match kind {
            RemoteMediaSourceKind::Jellyfin => {
                r#"UPDATE "JellyfinLibrary" SET "ShouldSyncItems" = ? WHERE "Id" = ?"#
            }
            RemoteMediaSourceKind::Emby => {
                r#"UPDATE "EmbyLibrary" SET "ShouldSyncItems" = ? WHERE "Id" = ?"#
            }
            RemoteMediaSourceKind::Plex => {
                r#"UPDATE "PlexLibrary" SET "ShouldSyncItems" = ? WHERE "Id" = ?"#
            }
        };
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        for preference in preferences {
            sqlx::query(sql)
                .bind(preference.should_sync)
                .bind(preference.id)
                .execute(&mut *tx)
                .await
                .repository()?;
        }
        tx.commit().await.repository()
    }

    async fn list_path_replacements_admin(
        &self,
        kind: RemoteMediaSourceKind,
        source_id: EntityId,
    ) -> Result<Vec<PathReplacementAdmin>> {
        let sql = match kind {
            RemoteMediaSourceKind::Jellyfin => {
                r#"SELECT "Id", COALESCE("JellyfinPath", '') AS "RemotePath",
                          COALESCE("LocalPath", '') AS "LocalPath"
                   FROM "JellyfinPathReplacement"
                   WHERE "JellyfinMediaSourceId" = ? ORDER BY "Id""#
            }
            RemoteMediaSourceKind::Emby => {
                r#"SELECT "Id", COALESCE("EmbyPath", '') AS "RemotePath",
                          COALESCE("LocalPath", '') AS "LocalPath"
                   FROM "EmbyPathReplacement"
                   WHERE "EmbyMediaSourceId" = ? ORDER BY "Id""#
            }
            RemoteMediaSourceKind::Plex => {
                r#"SELECT "Id", COALESCE("PlexPath", '') AS "RemotePath",
                          COALESCE("LocalPath", '') AS "LocalPath"
                   FROM "PlexPathReplacement"
                   WHERE "PlexMediaSourceId" = ? ORDER BY "Id""#
            }
        };
        let rows = sqlx::query(sql)
            .bind(source_id)
            .fetch_all(&self.0)
            .await
            .repository()?;
        rows.iter()
            .map(|row| {
                Ok(PathReplacementAdmin {
                    id: row.try_get("Id").repository()?,
                    remote_path: row.try_get("RemotePath").repository()?,
                    local_path: row.try_get("LocalPath").repository()?,
                })
            })
            .collect()
    }

    async fn save_path_replacements_admin(
        &self,
        kind: RemoteMediaSourceKind,
        source_id: EntityId,
        paths: &[PathReplacementAdmin],
    ) -> Result<()> {
        let (delete_sql, insert_sql) = match kind {
            RemoteMediaSourceKind::Jellyfin => (
                r#"DELETE FROM "JellyfinPathReplacement" WHERE "JellyfinMediaSourceId" = ?"#,
                r#"INSERT INTO "JellyfinPathReplacement"
                   ("JellyfinPath", "LocalPath", "JellyfinMediaSourceId") VALUES (?, ?, ?)"#,
            ),
            RemoteMediaSourceKind::Emby => (
                r#"DELETE FROM "EmbyPathReplacement" WHERE "EmbyMediaSourceId" = ?"#,
                r#"INSERT INTO "EmbyPathReplacement"
                   ("EmbyPath", "LocalPath", "EmbyMediaSourceId") VALUES (?, ?, ?)"#,
            ),
            RemoteMediaSourceKind::Plex => (
                r#"DELETE FROM "PlexPathReplacement" WHERE "PlexMediaSourceId" = ?"#,
                r#"INSERT INTO "PlexPathReplacement"
                   ("PlexPath", "LocalPath", "PlexMediaSourceId") VALUES (?, ?, ?)"#,
            ),
        };
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        sqlx::query(delete_sql)
            .bind(source_id)
            .execute(&mut *tx)
            .await
            .repository()?;
        for path in paths {
            sqlx::query(insert_sql)
                .bind(&path.remote_path)
                .bind(&path.local_path)
                .bind(source_id)
                .execute(&mut *tx)
                .await
                .repository()?;
        }
        tx.commit().await.repository()
    }

    async fn delete_all_plex_sources_admin(&self) -> Result<()> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        sqlx::query(
            r#"DELETE FROM "ConfigElement" WHERE "Key" LIKE 'plex.%auth_token%'
               OR "Key" IN ('plex.client_identifier', 'plex.pending_flow', 'plex.pending_pin_code')"#,
        )
            .execute(&mut *tx)
            .await
            .repository()?;
        sqlx::query(
            r#"DELETE FROM "MediaSource" WHERE "Id" IN (SELECT "Id" FROM "PlexMediaSource")"#,
        )
        .execute(&mut *tx)
        .await
        .repository()?;
        tx.commit().await.repository()
    }
}

async fn upsert_source<T>(
    pool: &Pool<crate::db::Db>,
    base: &MediaSource,
    provider: &T,
) -> Result<()>
where
    T: ProviderUpsert + Sync,
{
    let mut tx = crate::db::begin_write(pool).await.repository()?;
    // "MediaSource" only has "Id"
    sqlx::query(r#"INSERT OR IGNORE INTO "MediaSource" ("Id") VALUES (?)"#)
        .bind(base.id)
        .execute(&mut *tx)
        .await
        .repository()?;

    provider.upsert(&mut tx).await?;

    tx.commit().await.repository()?;
    Ok(())
}

trait ProviderUpsert {
    fn upsert<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'_, crate::db::Db>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>>;
}

impl ProviderUpsert for PlexMediaSource {
    fn upsert<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'_, crate::db::Db>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            sqlx::query(upsert_sql!(
                r#"INSERT INTO "PlexMediaSource" ("Id", "ServerName", "ClientIdentifier", "MissingSince")
                 VALUES (?, ?, ?, ?)"#,
                &[&["Id"]],
            ))
            .bind(self.media_source.id)
            .bind(&self.server_name)
            .bind(&self.machine_identifier)
            .bind(encode_optional_datetime(self.missing_since))
            .execute(&mut **tx)
            .await
            .repository()?;

            sqlx::query(r#"DELETE FROM "PlexConnection" WHERE "PlexMediaSourceId" = ?"#)
                .bind(self.media_source.id)
                .execute(&mut **tx)
                .await
                .repository()?;
            for connection in &self.connections {
                sqlx::query(
                    r#"REPLACE INTO "PlexConnection" ("Id", "PlexMediaSourceId", "IsActive", "Uri")
                     VALUES (?, ?, ?, ?)"#,
                )
                .bind(connection.id)
                .bind(self.media_source.id)
                .bind(connection.is_active)
                .bind(&connection.uri)
                .execute(&mut **tx)
                .await
                .repository()?;
            }

            sqlx::query(r#"DELETE FROM "PlexPathReplacement" WHERE "PlexMediaSourceId" = ?"#)
                .bind(self.media_source.id)
                .execute(&mut **tx)
                .await
                .repository()?;
            for replacement in &self.path_replacements {
                sqlx::query(
                    r#"REPLACE INTO "PlexPathReplacement" (
                        "Id", "PlexMediaSourceId", "PlexPath", "LocalPath"
                     ) VALUES (?, ?, ?, ?)"#,
                )
                .bind(replacement.id)
                .bind(self.media_source.id)
                .bind(&replacement.path)
                .bind(&replacement.replacement_path)
                .execute(&mut **tx)
                .await
                .repository()?;
            }

            Ok(())
        })
    }
}

impl ProviderUpsert for JellyfinMediaSource {
    fn upsert<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'_, crate::db::Db>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            sqlx::query(upsert_sql!(
                r#"INSERT INTO "JellyfinMediaSource" (
                    "Id", "ServerName", "OperatingSystem", "LastCollectionsScan"
                 ) VALUES (?, ?, ?, ?)"#,
                &[&["Id"]],
            ))
            .bind(self.media_source.id)
            .bind(&self.server_name)
            .bind(&self.operating_system)
            .bind(encode_optional_datetime(self.last_collections_scan))
            .execute(&mut **tx)
            .await
            .repository()?;

            sqlx::query(r#"DELETE FROM "JellyfinConnection" WHERE "JellyfinMediaSourceId" = ?"#)
                .bind(self.media_source.id)
                .execute(&mut **tx)
                .await
                .repository()?;
            for connection in &self.connections {
                sqlx::query(
                    r#"REPLACE INTO "JellyfinConnection" ("Id", "JellyfinMediaSourceId", "Address")
                     VALUES (?, ?, ?)"#,
                )
                .bind(connection.id)
                .bind(self.media_source.id)
                .bind(&connection.address)
                .execute(&mut **tx)
                .await
                .repository()?;
            }

            sqlx::query(
                r#"DELETE FROM "JellyfinPathReplacement" WHERE "JellyfinMediaSourceId" = ?"#,
            )
            .bind(self.media_source.id)
            .execute(&mut **tx)
            .await
            .repository()?;
            for replacement in &self.path_replacements {
                sqlx::query(
                    r#"REPLACE INTO "JellyfinPathReplacement" (
                        "Id", "JellyfinMediaSourceId", "JellyfinPath", "LocalPath"
                     ) VALUES (?, ?, ?, ?)"#,
                )
                .bind(replacement.id)
                .bind(self.media_source.id)
                .bind(&replacement.path)
                .bind(&replacement.replacement_path)
                .execute(&mut **tx)
                .await
                .repository()?;
            }

            Ok(())
        })
    }
}

impl ProviderUpsert for EmbyMediaSource {
    fn upsert<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'_, crate::db::Db>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            sqlx::query(upsert_sql!(
                r#"INSERT INTO "EmbyMediaSource" (
                    "Id", "ServerName", "OperatingSystem", "LastCollectionsScan"
                 ) VALUES (?, ?, ?, ?)"#,
                &[&["Id"]],
            ))
            .bind(self.media_source.id)
            .bind(&self.server_name)
            .bind(&self.operating_system)
            .bind(encode_optional_datetime(self.last_collections_scan))
            .execute(&mut **tx)
            .await
            .repository()?;

            sqlx::query(r#"DELETE FROM "EmbyConnection" WHERE "EmbyMediaSourceId" = ?"#)
                .bind(self.media_source.id)
                .execute(&mut **tx)
                .await
                .repository()?;
            for connection in &self.connections {
                sqlx::query(
                    r#"REPLACE INTO "EmbyConnection" ("Id", "EmbyMediaSourceId", "Address")
                     VALUES (?, ?, ?)"#,
                )
                .bind(connection.id)
                .bind(self.media_source.id)
                .bind(&connection.address)
                .execute(&mut **tx)
                .await
                .repository()?;
            }

            sqlx::query(r#"DELETE FROM "EmbyPathReplacement" WHERE "EmbyMediaSourceId" = ?"#)
                .bind(self.media_source.id)
                .execute(&mut **tx)
                .await
                .repository()?;
            for replacement in &self.path_replacements {
                sqlx::query(
                    r#"REPLACE INTO "EmbyPathReplacement" (
                        "Id", "EmbyMediaSourceId", "EmbyPath", "LocalPath"
                     ) VALUES (?, ?, ?, ?)"#,
                )
                .bind(replacement.id)
                .bind(self.media_source.id)
                .bind(&replacement.path)
                .bind(&replacement.replacement_path)
                .execute(&mut **tx)
                .await
                .repository()?;
            }

            Ok(())
        })
    }
}

/// Clears the two `ON DELETE RESTRICT` edges below a `LibraryPath` so its
/// cascade delete can succeed.
///
/// `LibraryFolder.ParentId` and `MediaFile.LibraryFolderId` are `RESTRICT`
/// (`ErsatzTV` schema parity), and `SQLite` checks `RESTRICT` per row in the
/// middle of a cascade: a parent folder removed before its child, or a folder
/// removed before the media files inside it, aborts the whole delete with
/// `FOREIGN KEY constraint failed`. `ErsatzTV` avoids this by deleting the media
/// items first and then each folder children-first; detaching the folder tree
/// achieves the same in two set-based statements, after which the normal
/// `LibraryPath` cascade removes the folders.
async fn release_library_path_restrictions(
    conn: &mut <crate::db::Db as sqlx::Database>::Connection,
    library_path_id: EntityId,
) -> Result<()> {
    sqlx::query(r#"DELETE FROM "MediaItem" WHERE "LibraryPathId" = ?"#)
        .bind(library_path_id)
        .execute(&mut *conn)
        .await
        .repository()?;
    sqlx::query(r#"UPDATE "LibraryFolder" SET "ParentId" = NULL WHERE "LibraryPathId" = ?"#)
        .bind(library_path_id)
        .execute(&mut *conn)
        .await
        .repository()?;
    Ok(())
}

async fn fetch_base_source(
    pool: &Pool<crate::db::Db>,
    id: EntityId,
    expected_kind: MediaSourceKind,
) -> Result<MediaSource> {
    // Verify the MediaSource row exists
    let exists: bool = sqlx::query_scalar::<_, bool>(
        r#"SELECT EXISTS(SELECT 1 FROM "MediaSource" WHERE "Id" = ?)"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .repository()?;

    if !exists {
        return Err(super::common::not_found(
            "media source",
            id,
            sqlx::Error::RowNotFound,
        ));
    }

    Ok(MediaSource {
        id,
        name: String::new(),
        kind: expected_kind,
        last_scan: None,
    })
}

async fn save_remote_api_key(
    tx: &mut sqlx::Transaction<'_, crate::db::Db>,
    provider: &str,
    address: &str,
    api_key: &str,
    multiple_sources: bool,
) -> Result<()> {
    // Scanners prefer scoped credentials and only allow global fallback for a
    // single source. Keep an existing scoped override in sync on key rotation.
    let scoped_key = format!("{provider}.api_key.{address}");
    if provider == "jellyfin" {
        sqlx::query(r#"DELETE FROM "ConfigElement" WHERE "Key" = ? OR ("Key" = 'jellyfin.current_authorization_header' AND ?)"#)
            .bind(format!("jellyfin.authorization_header.{address}"))
            .bind(!multiple_sources)
            .execute(&mut **tx)
            .await
            .repository()?;
    }
    let upsert = r#"INSERT INTO "ConfigElement" ("Key", "Value") VALUES (?, ?)
                    ON CONFLICT("Key") DO UPDATE SET "Value" = excluded."Value""#;
    if !multiple_sources {
        sqlx::query(upsert)
            .bind(format!("{provider}.current_server_api_key"))
            .bind(api_key)
            .execute(&mut **tx)
            .await
            .repository()?;
    }
    let scoped = if multiple_sources {
        upsert
    } else {
        r#"UPDATE "ConfigElement" SET "Value" = ?2 WHERE "Key" = ?1"#
    };
    sqlx::query(scoped)
        .bind(scoped_key)
        .bind(api_key)
        .execute(&mut **tx)
        .await
        .repository()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn plex_artwork_connection_uses_the_owning_sources_uri_and_token() {
        let pool = crate::db::init("sqlite::memory:")
            .await
            .expect("initialize database");
        for source_id in [41_i64, 42] {
            sqlx::query(r#"INSERT INTO "MediaSource" ("Id") VALUES (?)"#)
                .bind(source_id)
                .execute(&pool)
                .await
                .expect("seed media source");
        }
        sqlx::query(
            r#"INSERT INTO "PlexMediaSource" ("Id", "ClientIdentifier", "ServerName")
               VALUES (41, 'alpha', 'Alpha'), (42, 'beta', 'Beta')"#,
        )
        .execute(&pool)
        .await
        .expect("seed Plex sources");
        sqlx::query(
            r#"INSERT INTO "PlexConnection" ("PlexMediaSourceId", "IsActive", "Uri")
               VALUES (41, 1, 'http://alpha.invalid'),
                      (42, 1, 'http://beta.invalid')"#,
        )
        .execute(&pool)
        .await
        .expect("seed Plex connections");
        sqlx::query(
            r#"INSERT INTO "ConfigElement" ("Key", "Value")
               VALUES ('plex.server_auth_token.alpha', 'alpha-token'),
                      ('plex.server_auth_token.beta', 'beta-token'),
                      ('plex.current_server_auth_token', 'wrong-global-token')"#,
        )
        .execute(&pool)
        .await
        .expect("seed Plex tokens");

        let repository = SqliteMediaSourceRepository(pool);
        assert_eq!(
            repository
                .plex_artwork_connection_admin(42)
                .await
                .expect("resolve artwork connection"),
            Some(PlexArtworkConnectionAdmin {
                address: "http://beta.invalid".to_owned(),
                token: "beta-token".to_owned(),
            })
        );
    }

    /// Seeds a local library whose single path holds a nested folder tree and
    /// a media file inside the child folder: the shape a real scan produces
    /// and the one that tripped the `RESTRICT` keys during cascade deletes.
    async fn seed_scanned_local_library(pool: &Pool<crate::db::Db>) {
        for sql in [
            r#"INSERT INTO "MediaSource" ("Id") VALUES (7)"#,
            r#"INSERT INTO "LocalMediaSource" ("Id") VALUES (7)"#,
            r#"INSERT INTO "Library" ("Id", "MediaSourceId", "MediaKind", "Name")
               VALUES (19, 7, 1, 'Scanned')"#,
            r#"INSERT INTO "LocalLibrary" ("Id") VALUES (19)"#,
            r#"INSERT INTO "LibraryPath" ("Id", "LibraryId", "Path") VALUES (30, 19, '/media/scanned')"#,
            r#"INSERT INTO "LibraryFolder" ("Id", "LibraryPathId", "ParentId", "Path")
               VALUES (40, 30, NULL, '/media/scanned'),
                      (41, 30, 40, '/media/scanned/season'),
                      (42, 30, 41, '/media/scanned/season/extras')"#,
            r#"INSERT INTO "MediaItem" ("Id", "LibraryPathId") VALUES (50, 30)"#,
            r#"INSERT INTO "Movie" ("Id") VALUES (50)"#,
            r#"INSERT INTO "MediaVersion" ("Id", "MovieId", "Name", "Duration", "VideoScanKind",
                 "DateAdded", "DateUpdated", "Width", "Height")
               VALUES (60, 50, 'Main', '00:20:00', 0, '2026-01-01 00:00:00',
                 '2026-01-01 00:00:00', 1920, 1080)"#,
            r#"INSERT INTO "MediaFile" ("Id", "LibraryFolderId", "MediaVersionId", "Path", "PathHash")
               VALUES (70, 41, 60, '/media/scanned/season/episode.mkv', 'episode-hash')"#,
        ] {
            sqlx::query(sql)
                .execute(pool)
                .await
                .expect("seed scanned library");
        }
    }

    async fn count(pool: &Pool<crate::db::Db>, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            r#"SELECT COUNT(*) FROM "{table}""#
        )))
        .fetch_one(pool)
        .await
        .expect("count rows")
    }

    #[tokio::test]
    async fn deleting_a_scanned_local_library_removes_its_folder_tree_and_media() {
        let pool = crate::db::init("sqlite::memory:")
            .await
            .expect("initialize database");
        seed_scanned_local_library(&pool).await;

        SqliteMediaSourceRepository(pool.clone())
            .delete_local_library_admin(19)
            .await
            .expect("delete scanned local library");

        for table in [
            "MediaSource",
            "Library",
            "LibraryPath",
            "LibraryFolder",
            "MediaItem",
            "MediaFile",
        ] {
            assert_eq!(count(&pool, table).await, 0, "{table} rows remain");
        }
    }

    #[tokio::test]
    async fn removing_a_scanned_path_from_a_local_library_removes_its_folder_tree() {
        let pool = crate::db::init("sqlite::memory:")
            .await
            .expect("initialize database");
        seed_scanned_local_library(&pool).await;

        SqliteMediaSourceRepository(pool.clone())
            .save_local_library_admin(&LocalLibraryAdmin {
                id: 19,
                name: "Scanned".to_owned(),
                media_kind: 1,
                paths: Vec::new(),
            })
            .await
            .expect("remove scanned path");

        assert_eq!(count(&pool, "Library").await, 1);
        for table in ["LibraryPath", "LibraryFolder", "MediaItem", "MediaFile"] {
            assert_eq!(count(&pool, table).await, 0, "{table} rows remain");
        }
    }
}
