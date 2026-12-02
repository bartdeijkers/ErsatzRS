use super::{SqliteJukeboxRepository, SqlxResultExt};
use async_trait::async_trait;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ersatzrs_core::repositories::jukebox::{JukeboxAccess, SourceRights};
use ersatzrs_core::repositories::{RepositoryError, Result};
use sha2::{Digest, Sha256};

#[async_trait]
impl JukeboxAccess for SqliteJukeboxRepository {
    async fn issue(&self, source: &str) -> Result<String> {
        if source.is_empty()
            || source.len() > 64
            || !source
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(RepositoryError::Validation {
                field: "source",
                message: "use 1 to 64 ASCII letters, digits, hyphens or underscores".into(),
            });
        }
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|_| {
            RepositoryError::unavailable("jukebox credential", "secure randomness unavailable")
        })?;
        let bearer = URL_SAFE_NO_PAD.encode(bytes);
        let digest: [u8; 32] = Sha256::digest(bearer.as_bytes()).into();
        sqlx::query(
            r#"INSERT INTO "JukeboxSource" ("Id","KeyDigest") VALUES (?,?)
            ON CONFLICT ("Id") DO UPDATE SET "KeyDigest"=excluded."KeyDigest""#,
        )
        .bind(source)
        .bind(digest.as_slice())
        .execute(&self.0)
        .await
        .repository()?;
        Ok(bearer)
    }

    async fn revoke(&self, source: &str) -> Result<()> {
        sqlx::query(r#"DELETE FROM "JukeboxSource" WHERE "Id"=?"#)
            .bind(source)
            .execute(&self.0)
            .await
            .repository()?;
        Ok(())
    }

    async fn grant(&self, source: &str, channel: i64, rights: Option<SourceRights>) -> Result<()> {
        if let Some(rights) = rights {
            sqlx::query(r#"INSERT INTO "JukeboxSourceChannel" ("SourceId","ChannelId","CanSubmit","CanCancel","AutomaticApproval")
                VALUES (?,?,?,?,?) ON CONFLICT ("SourceId","ChannelId") DO UPDATE SET
                "CanSubmit"=excluded."CanSubmit", "CanCancel"=excluded."CanCancel", "AutomaticApproval"=excluded."AutomaticApproval""#)
                .bind(source).bind(channel).bind(rights.can_submit).bind(rights.can_cancel).bind(rights.automatic_approval)
                .execute(&self.0).await.repository()?;
        } else {
            sqlx::query(
                r#"DELETE FROM "JukeboxSourceChannel" WHERE "SourceId"=? AND "ChannelId"=?"#,
            )
            .bind(source)
            .bind(channel)
            .execute(&self.0)
            .await
            .repository()?;
        }
        Ok(())
    }

    async fn resolve(
        &self,
        digest: &[u8; 32],
        channel: i64,
    ) -> Result<Option<(String, SourceRights)>> {
        let row: Option<(String,bool,bool,bool)> = sqlx::query_as(
            r#"SELECT s."Id",g."CanSubmit",g."CanCancel",g."AutomaticApproval" FROM "JukeboxSource" s
            JOIN "JukeboxSourceChannel" g ON g."SourceId"=s."Id" WHERE s."KeyDigest"=? AND g."ChannelId"=?"#)
            .bind(digest.as_slice()).bind(channel).fetch_optional(&self.0).await.repository()?;
        Ok(
            row.map(|(source, can_submit, can_cancel, automatic_approval)| {
                (
                    source,
                    SourceRights {
                        can_submit,
                        can_cancel,
                        automatic_approval,
                    },
                )
            }),
        )
    }
}
