//! Atomic ADR 0122 configuration foundation; no package or page activation.

use async_trait::async_trait;
use ersatzrs_core::repositories::{
    ChannelTeletextBindingSave, RepositoryError, Result, TeletextProfileMutation as M,
    TeletextProfileRejection as R, TeletextProfileRepository, TeletextProfileSave,
    TeletextProfileSaveResult,
};
use ersatzrs_domain::{
    validate_teletext_profile_values, ChannelTeletextBinding, ChannelTeletextBindingRead, EntityId,
    TeletextChannelSelectionSnapshot, TeletextEffectiveChannelSelectionSnapshot,
    TeletextInstallationRead, TeletextInstallationSnapshot, TeletextProfile,
    TeletextProfileAvailability as A, TeletextProfileCandidateSnapshot, TeletextProfileRead,
    TeletextProfileSetting, TeletextProfileValue, TeletextScriptedBaseSelection,
    TeletextSecretReferenceKind, TeletextSelectionSnapshot, MAX_TELETEXT_PAGE_RECORDS,
};
use ersatzrs_time::{DateTime, Utc};
use sqlx::{Row as _, Transaction};

use super::SqlxResultExt as _;
use crate::{
    addons::teletext_profile_settings::{configuration, configuration_with_settings},
    db::{Db, DbPool, DbRow},
};

/// Transactional named profile/base binding adapter. No runtime readiness claim.
#[derive(Clone)]
pub struct SqliteTeletextProfileRepository(pub DbPool);

const GUIDE: &str = "org.ersatzrs.addon.tvguide-teletext";

/// Configuration for an unpublished Atlas guide preview. It has no binding or publication identity.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct AtlasGuideSettings {
    pub channel: EntityId,
    pub installation: TeletextInstallationSnapshot,
    pub settings: Vec<TeletextProfileSetting>,
}

impl SqliteTeletextProfileRepository {
    /// Resolve working page reservations with the same profile, staged binding,
    /// and inherited settings used by Atlas, within the caller's review/save.
    pub(crate) async fn group_page_settings(
        conn: &mut sqlx::SqliteConnection,
        channel: EntityId,
        default_guide: bool,
    ) -> Result<Vec<(String, Vec<TeletextProfileSetting>)>> {
        // Read-only savepoint within the group transaction.
        let mut tx = sqlx::Connection::begin(conn).await.repository()?;
        let mut settings: Vec<_> = match base_dependencies(&mut tx, channel, true).await? {
            M::Saved(snapshot) => snapshot
                .bindings
                .into_iter()
                .map(|b| (b.addon_id, b.effective_settings))
                .collect(),
            M::Rejected(_) => Vec::new(),
        };
        // Before the first Atlas save, the UI also prefills an installed guide
        // in an unbound channel. Its index and source pages occupy numbers.
        if default_guide && !settings.iter().any(|(id, _)| id == GUIDE) {
            if let Some(guide) = Self::guide_settings(&mut tx, channel).await? {
                settings.push((GUIDE.to_owned(), guide.settings));
            }
        }
        tx.commit().await.repository()?;
        Ok(settings)
    }

    pub(crate) async fn atlas_guide_settings(
        &self,
        channel: EntityId,
    ) -> Result<Option<AtlasGuideSettings>> {
        // Read-only transaction: the binding, profile and installation belong to one preview.
        let mut tx = self.0.begin().await.repository()?;
        Self::guide_settings(&mut tx, channel).await
    }

    async fn guide_settings(
        tx: &mut Transaction<'_, Db>,
        channel: EntityId,
    ) -> Result<Option<AtlasGuideSettings>> {
        if !channel_exists(tx, channel).await? {
            return Ok(None);
        }
        if let Some(binding) = load_binding(tx, channel, GUIDE).await? {
            if let M::Saved(valid) = validated_profile(tx, GUIDE, binding.profile_id).await? {
                return Ok(
                    (valid.contract == ersatzrs_domain::TeletextPageContract::V3).then_some(
                        AtlasGuideSettings {
                            channel,
                            installation: valid.profile.validated_installation,
                            settings: valid.effective_settings,
                        },
                    ),
                );
            }
        }
        let config = configuration_with_settings(tx, GUIDE, Some(&[])).await?;
        if config.installation.availability != A::Configured
            || config.contract != Some(ersatzrs_domain::TeletextPageContract::V3)
        {
            return Ok(None);
        }
        Ok(config
            .installation
            .snapshot
            .zip(config.effective_settings)
            .map(|(installation, settings)| AtlasGuideSettings {
                channel,
                installation,
                settings,
            }))
    }
}

/// Recheck a complete effective origin in the caller's existing transaction.
pub(super) async fn recheck_effective_in_transaction(
    tx: &mut Transaction<'_, Db>,
    expected: &TeletextEffectiveChannelSelectionSnapshot,
    when: DateTime<Utc>,
) -> Result<M<TeletextEffectiveChannelSelectionSnapshot>> {
    effective_selection::recheck_in_transaction(tx, expected, when).await
}

/// Confirm an accepted effective original without adopting latest host links.
/// New Check/publication still use the exact effective snapshot recheck.
pub(super) async fn recheck_published_effective_in_transaction(
    tx: &mut Transaction<'_, Db>,
    expected: &TeletextEffectiveChannelSelectionSnapshot,
    when: DateTime<Utc>,
) -> Result<M<TeletextEffectiveChannelSelectionSnapshot>> {
    effective_selection::recheck_published_in_transaction(tx, expected, when).await
}

#[path = "teletext_effective_selection.rs"]
mod effective_selection;

#[async_trait]
impl TeletextProfileRepository for SqliteTeletextProfileRepository {
    async fn installation_snapshot(&self, addon_id: &str) -> Result<TeletextInstallationRead> {
        // Read-only transaction: observe installation and dependencies consistently.
        let mut tx = self.0.begin().await.repository()?;
        configuration(&mut tx, addon_id, None).await
    }

    async fn list_profiles(&self, addon_id: &str) -> Result<Vec<TeletextProfileRead>> {
        // Read-only transaction: profiles and effective settings share one snapshot.
        let mut tx = self.0.begin().await.repository()?;
        let rows = sqlx::query(
            r#"SELECT * FROM "TeletextProfile" WHERE "AddonId" = ? ORDER BY "Name", "Id""#,
        )
        .bind(addon_id)
        .fetch_all(&mut *tx)
        .await
        .repository()?;
        let mut profiles = Vec::with_capacity(rows.len());
        for row in rows {
            let profile = profile_from_row(&mut tx, &row).await?;
            let availability = profile_availability(&mut tx, &profile).await?;
            profiles.push(TeletextProfileRead {
                profile,
                availability,
            });
        }
        Ok(profiles)
    }

    async fn channel_bindings(
        &self,
        channel_id: EntityId,
    ) -> Result<Vec<ChannelTeletextBindingRead>> {
        // Read-only transaction: retained bindings and profile validity are coherent.
        let mut tx = self.0.begin().await.repository()?;
        let rows = sqlx::query(
            r#"SELECT * FROM "ChannelTeletextBinding" WHERE "ChannelId" = ? ORDER BY "AddonId""#,
        )
        .bind(channel_id)
        .fetch_all(&mut *tx)
        .await
        .repository()?;
        let mut bindings = Vec::with_capacity(rows.len());
        for row in rows {
            let binding = binding_from_row(&row)?;
            let profile = load_profile(&mut tx, binding.profile_id)
                .await?
                .ok_or_else(|| decode_error("missing selected profile"))?;
            let availability = profile_availability(&mut tx, &profile).await?;
            bindings.push(ChannelTeletextBindingRead {
                binding,
                availability,
            });
        }
        Ok(bindings)
    }

    async fn invocation_snapshot(
        &self,
        channel_id: EntityId,
        addon_id: &str,
        expected_binding_revision: i64,
    ) -> Result<M<TeletextSelectionSnapshot>> {
        // Read-only transaction: observe one coherent binding, profile and settings snapshot.
        let mut tx = self.0.begin().await.repository()?;
        if !channel_exists(&mut tx, channel_id).await? {
            return Ok(M::Rejected(R::MissingChannel));
        }
        let current = load_binding(&mut tx, channel_id, addon_id).await?;
        let binding = if let Some(binding) = current
            .as_ref()
            .filter(|b| b.revision == expected_binding_revision)
        {
            binding.clone()
        } else {
            // A checked channel save grants a prospective invocation. Existing
            // outputs keep using their committed binding revision during preparation.
            let row = sqlx::query(
                r#"SELECT * FROM "TeletextAtlasBindingDraft"
                WHERE "ChannelId"=? AND "AddonId"=? AND "Revision"=? AND "ExpectedRevision"=?"#,
            )
            .bind(channel_id)
            .bind(addon_id)
            .bind(expected_binding_revision)
            .bind(current.as_ref().map_or(0, |b| b.revision))
            .fetch_optional(&mut *tx)
            .await
            .repository()?;
            let Some(row) = row else {
                return Ok(M::Rejected(if current.is_some() {
                    R::Conflict
                } else {
                    R::MissingBinding
                }));
            };
            binding_from_row(&row)?
        };
        selection_for_binding(&mut tx, &binding).await
    }

    async fn channel_invocation_snapshot(
        &self,
        channel_id: EntityId,
    ) -> Result<M<TeletextChannelSelectionSnapshot>> {
        // Read-only transaction: no publication or configuration writes.
        let mut tx = self.0.begin().await.repository()?;
        channel_snapshot_in_transaction(&mut tx, channel_id).await
    }

    async fn published_channel_dependencies(
        &self,
        channel_id: EntityId,
    ) -> Result<M<TeletextChannelSelectionSnapshot>> {
        // Read-only transaction: observe real dependencies without adopting host edits.
        let mut tx = self.0.begin().await.repository()?;
        channel_published_dependencies_in_transaction(&mut tx, channel_id).await
    }

    async fn candidate_snapshot(
        &self,
        channel_id: EntityId,
        addon_id: &str,
        profile_id: EntityId,
    ) -> Result<M<TeletextProfileCandidateSnapshot>> {
        // Read-only transaction: candidate eligibility is independent of the base choice.
        let mut tx = self.0.begin().await.repository()?;
        candidate_in_transaction(&mut tx, channel_id, addon_id, profile_id).await
    }

    async fn scripted_base_selection(
        &self,
        channel_id: EntityId,
        addon_id: &str,
    ) -> Result<M<TeletextScriptedBaseSelection>> {
        // Read-only transaction: membership observation grants no configuration write.
        let mut tx = self.0.begin().await.repository()?;
        scripted_base_in_transaction(&mut tx, channel_id, addon_id).await
    }

    async fn recheck_candidate_snapshot(
        &self,
        expected: &TeletextProfileCandidateSnapshot,
    ) -> Result<M<TeletextProfileCandidateSnapshot>> {
        // Read-only transaction: no selection, installation or publication writes.
        let mut tx = self.0.begin().await.repository()?;
        match candidate_in_transaction(
            &mut tx,
            expected.channel_id,
            &expected.addon_id,
            expected.profile_id,
        )
        .await?
        {
            M::Saved(current) if current != *expected => Ok(M::Rejected(R::Conflict)),
            current => Ok(current),
        }
    }

    async fn effective_channel_snapshot(
        &self,
        channel_id: EntityId,
        when: DateTime<Utc>,
    ) -> Result<M<TeletextEffectiveChannelSelectionSnapshot>> {
        // Read-only transaction: exact base and published origins share one observation.
        let mut tx = self.0.begin().await.repository()?;
        effective_selection::read_in_transaction(&mut tx, channel_id, when).await
    }

    async fn published_effective_channel_dependencies(
        &self,
        channel_id: EntityId,
        when: DateTime<Utc>,
    ) -> Result<M<TeletextEffectiveChannelSelectionSnapshot>> {
        // Read-only transaction: observe real dependencies without adopting host edits.
        let mut tx = self.0.begin().await.repository()?;
        effective_selection::read_published_dependencies_in_transaction(&mut tx, channel_id, when)
            .await
    }

    async fn recheck_effective_channel_snapshot(
        &self,
        expected: &TeletextEffectiveChannelSelectionSnapshot,
        when: DateTime<Utc>,
    ) -> Result<M<TeletextEffectiveChannelSelectionSnapshot>> {
        // Read-only transaction: never substitute a fresh target for the captured fence.
        let mut tx = self.0.begin().await.repository()?;
        effective_selection::recheck_in_transaction(&mut tx, expected, when).await
    }

    async fn save_profile(
        &self,
        save: &TeletextProfileSave,
    ) -> Result<M<TeletextProfileSaveResult>> {
        if validate_teletext_profile_values(&save.name, &save.settings).is_err() {
            return Ok(M::Rejected(R::InvalidValues));
        }
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        if let Some(rejection) =
            installation_rejection(&mut tx, &save.addon_id, &save.expected_installation).await?
        {
            return Ok(M::Rejected(rejection));
        }
        if let Some((id, revision)) = save.existing {
            if let Some(rejection) =
                profile_rejection(&mut tx, &save.addon_id, id, revision).await?
            {
                return Ok(M::Rejected(rejection));
            }
            if revision == i64::MAX {
                return Ok(M::Rejected(R::RevisionLimit));
            }
        }
        let conflict: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "TeletextProfile"
            WHERE "AddonId" = ? AND "Name" = ? AND "IsDeleted" = 0 AND "Id" != ?)"#,
        )
        .bind(&save.addon_id)
        .bind(&save.name)
        .bind(save.existing.map_or(0, |(id, _)| id))
        .fetch_one(&mut *tx)
        .await
        .repository()?;
        if conflict {
            return Ok(M::Rejected(R::NameConflict));
        }
        if configuration(&mut tx, &save.addon_id, Some(&save.settings))
            .await?
            .availability
            != A::Configured
        {
            return Ok(M::Rejected(R::InvalidSettings));
        }
        if let Some((id, _)) = save.existing {
            if dependent_revision_limit(&mut tx, id).await? {
                return Ok(M::Rejected(R::RevisionLimit));
            }
        }
        let id = write_profile(&mut tx, save).await?;
        replace_settings(&mut tx, id, &save.settings).await?;
        let affected = invalidate_bindings(&mut tx, id).await?;
        let profile = load_profile(&mut tx, id)
            .await?
            .ok_or_else(|| decode_error("saved profile missing"))?;
        tx.commit().await.repository()?;
        Ok(M::Saved(TeletextProfileSaveResult {
            profile,
            dependent_bindings_changed: affected,
        }))
    }

    async fn save_binding(
        &self,
        save: &ChannelTeletextBindingSave,
    ) -> Result<M<ChannelTeletextBinding>> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        let result = save_binding_in_transaction(&mut tx, save).await?;
        tx.commit().await.repository()?;
        Ok(result)
    }

    async fn disable_binding(
        &self,
        channel_id: EntityId,
        addon_id: &str,
        expected_binding_revision: i64,
    ) -> Result<M<ChannelTeletextBinding>> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        if !channel_exists(&mut tx, channel_id).await? {
            return Ok(M::Rejected(R::MissingChannel));
        }
        let Some(binding) = load_binding(&mut tx, channel_id, addon_id).await? else {
            return Ok(M::Rejected(R::MissingBinding));
        };
        if binding.revision != expected_binding_revision {
            return Ok(M::Rejected(R::Conflict));
        }
        if binding.revision == i64::MAX {
            return Ok(M::Rejected(R::RevisionLimit));
        }
        sqlx::query(
            r#"UPDATE "ChannelTeletextBinding" SET "Enabled" = 0, "Revision" = "Revision" + 1
            WHERE "ChannelId" = ? AND "AddonId" = ? AND "Revision" = ?"#,
        )
        .bind(channel_id)
        .bind(addon_id)
        .bind(expected_binding_revision)
        .execute(&mut *tx)
        .await
        .repository()?;
        let updated = ChannelTeletextBinding {
            enabled: false,
            revision: binding.revision + 1,
            ..binding
        };
        tx.commit().await.repository()?;
        Ok(M::Saved(updated))
    }

    async fn tombstone_profile(
        &self,
        addon_id: &str,
        profile_id: EntityId,
        expected_revision: i64,
    ) -> Result<M<TeletextProfileSaveResult>> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        if let Some(rejection) =
            profile_rejection(&mut tx, addon_id, profile_id, expected_revision).await?
        {
            return Ok(M::Rejected(rejection));
        }
        if expected_revision == i64::MAX {
            return Ok(M::Rejected(R::RevisionLimit));
        }
        if dependent_revision_limit(&mut tx, profile_id).await? {
            return Ok(M::Rejected(R::RevisionLimit));
        }
        sqlx::query(r#"UPDATE "TeletextProfile" SET "IsDeleted" = 1, "Revision" = "Revision" + 1 WHERE "Id" = ?"#)
            .bind(profile_id).execute(&mut *tx).await.repository()?;
        let affected = invalidate_bindings(&mut tx, profile_id).await?;
        let profile = load_profile(&mut tx, profile_id)
            .await?
            .ok_or_else(|| decode_error("tombstoned profile missing"))?;
        tx.commit().await.repository()?;
        Ok(M::Saved(TeletextProfileSaveResult {
            profile,
            dependent_bindings_changed: affected,
        }))
    }
}

// One canonical snapshot policy for preparation and publication-request CAS.
// The caller owns the transaction; publication uses BEGIN IMMEDIATE so no
// writer can change membership, profiles or installed settings before commit.
pub(super) async fn save_binding_in_transaction(
    tx: &mut Transaction<'_, Db>,
    save: &ChannelTeletextBindingSave,
) -> Result<M<ChannelTeletextBinding>> {
    if !channel_exists(tx, save.channel_id).await? {
        return Ok(M::Rejected(R::MissingChannel));
    }
    if let Some(rejection) =
        installation_rejection(tx, &save.addon_id, &save.expected_installation).await?
    {
        return Ok(M::Rejected(rejection));
    }
    if let Some(rejection) = profile_rejection(
        tx,
        &save.addon_id,
        save.profile_id,
        save.expected_profile_revision,
    )
    .await?
    {
        return Ok(M::Rejected(rejection));
    }
    let profile = load_profile(tx, save.profile_id)
        .await?
        .ok_or_else(|| decode_error("selected profile missing"))?;
    if profile_availability(tx, &profile).await? != A::Configured {
        return Ok(M::Rejected(R::InvalidSettings));
    }
    let current = load_binding(tx, save.channel_id, &save.addon_id).await?;
    if current.as_ref().map(|binding| binding.revision) != save.expected_binding_revision {
        return Ok(M::Rejected(R::Conflict));
    }
    if current
        .as_ref()
        .is_some_and(|binding| binding.revision == i64::MAX)
    {
        return Ok(M::Rejected(R::RevisionLimit));
    }
    sqlx::query(r#"INSERT INTO "ChannelTeletextBinding" ("ChannelId", "AddonId", "ProfileId", "Enabled", "Revision")
            VALUES (?, ?, ?, ?, 1) ON CONFLICT("ChannelId", "AddonId") DO UPDATE
            SET "ProfileId" = excluded."ProfileId", "Enabled" = excluded."Enabled", "Revision" = "Revision" + 1"#)
            .bind(save.channel_id).bind(&save.addon_id).bind(save.profile_id).bind(save.enabled)
            .execute(&mut **tx).await.repository()?;
    let binding = load_binding(tx, save.channel_id, &save.addon_id)
        .await?
        .ok_or_else(|| decode_error("saved binding missing"))?;
    Ok(M::Saved(binding))
}

pub(super) async fn channel_snapshot_in_transaction(
    tx: &mut Transaction<'_, Db>,
    channel_id: EntityId,
) -> Result<M<TeletextChannelSelectionSnapshot>> {
    let mut snapshot = match base_dependencies(tx, channel_id, true).await? {
        M::Saved(snapshot) => snapshot,
        M::Rejected(reason) => return Ok(M::Rejected(reason)),
    };
    // ADR 0120 amendment (2026-11-07): one host-owned custom pages producer
    // while at least one linked element is switched on. Its identity is
    // constant, so element and link edits never disturb live output.
    let custom_pages: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "ChannelTeletextElement"
            WHERE "ChannelId" = ? AND "IsEnabled" = 1"#,
    )
    .bind(channel_id)
    .fetch_one(&mut **tx)
    .await
    .repository()?;
    if custom_pages > 0 {
        let custom = ersatzrs_domain::teletext_custom_pages_selection(channel_id);
        let index = snapshot
            .bindings
            .partition_point(|binding| binding.addon_id < custom.addon_id);
        if snapshot
            .bindings
            .get(index)
            .is_some_and(|binding| binding.addon_id == custom.addon_id)
        {
            // An installed package can never own the reserved producer id.
            return Ok(M::Rejected(R::WrongAddon));
        }
        if snapshot.bindings.len() >= MAX_TELETEXT_PAGE_RECORDS {
            return Ok(M::Rejected(R::BindingLimit));
        }
        snapshot.bindings.insert(index, custom);
    }
    Ok(M::Saved(snapshot))
}

/// Bounded real Base profiles; published callers retain their original host.
pub(super) async fn channel_published_dependencies_in_transaction(
    tx: &mut Transaction<'_, Db>,
    channel_id: EntityId,
) -> Result<M<TeletextChannelSelectionSnapshot>> {
    base_dependencies(tx, channel_id, false).await
}

async fn base_dependencies(
    tx: &mut Transaction<'_, Db>,
    channel_id: EntityId,
    working: bool,
) -> Result<M<TeletextChannelSelectionSnapshot>> {
    if !channel_exists(tx, channel_id).await? {
        return Ok(M::Rejected(R::MissingChannel));
    }
    // Limit before decoding profiles/effective settings. Every enabled
    // producer must contribute at least one page to the eventual union.
    let limit = i64::try_from(MAX_TELETEXT_PAGE_RECORDS + 1)
        .map_err(|_| decode_error("binding resource limit"))?;
    let rows = sqlx::query(r#"WITH draft AS (
        SELECT d.* FROM "TeletextAtlasBindingDraft" d LEFT JOIN "ChannelTeletextBinding" b
          ON b."ChannelId"=d."ChannelId" AND b."AddonId"=d."AddonId"
        WHERE ? AND d."ChannelId"=? AND COALESCE(b."Revision",0)=d."ExpectedRevision")
        SELECT "ChannelId","AddonId","ProfileId","Enabled","Revision" FROM "ChannelTeletextBinding"
        WHERE "ChannelId"=? AND "Enabled"=1 AND "AddonId" NOT IN (SELECT "AddonId" FROM draft)
        UNION ALL SELECT "ChannelId","AddonId","ProfileId","Enabled","Revision" FROM draft WHERE "Enabled"=1
        ORDER BY "AddonId" LIMIT ?"#)
    .bind(working)
    .bind(channel_id)
    .bind(channel_id)
    .bind(limit)
    .fetch_all(&mut **tx)
    .await
    .repository()?;
    if rows.len() > MAX_TELETEXT_PAGE_RECORDS {
        return Ok(M::Rejected(R::BindingLimit));
    }
    let mut bindings = Vec::with_capacity(rows.len());
    for row in rows {
        let binding = binding_from_row(&row)?;
        match selection_for_binding(tx, &binding).await? {
            M::Saved(selection) => bindings.push(selection),
            M::Rejected(reason) => return Ok(M::Rejected(reason)),
        }
    }
    Ok(M::Saved(TeletextChannelSelectionSnapshot {
        channel_id,
        bindings,
    }))
}

async fn installation_rejection(
    tx: &mut Transaction<'_, Db>,
    addon_id: &str,
    expected: &TeletextInstallationSnapshot,
) -> Result<Option<R>> {
    if expected.addon_id != addon_id {
        return Ok(Some(R::WrongAddon));
    }
    let current = configuration(tx, addon_id, None).await?;
    if current.availability != A::Configured {
        return Ok(Some(R::InstallationUnavailable));
    }
    Ok((current.snapshot.as_ref() != Some(expected)).then_some(R::Conflict))
}

async fn profile_rejection(
    tx: &mut Transaction<'_, Db>,
    addon_id: &str,
    id: EntityId,
    expected_revision: i64,
) -> Result<Option<R>> {
    let Some(profile) = load_profile(tx, id).await? else {
        return Ok(Some(R::MissingProfile));
    };
    Ok(if profile.addon_id != addon_id {
        Some(R::WrongAddon)
    } else if profile.deleted {
        Some(R::DeletedProfile)
    } else if profile.revision != expected_revision {
        Some(R::Conflict)
    } else {
        None
    })
}

// One validation policy for single producer and complete enabled membership.
async fn selection_for_binding(
    tx: &mut Transaction<'_, Db>,
    binding: &ChannelTeletextBinding,
) -> Result<M<TeletextSelectionSnapshot>> {
    if !binding.enabled {
        return Ok(M::Rejected(R::DisabledBinding));
    }
    let validated = match validated_profile(tx, &binding.addon_id, binding.profile_id).await? {
        M::Saved(validated) => validated,
        M::Rejected(reason) => return Ok(M::Rejected(reason)),
    };
    Ok(M::Saved(TeletextSelectionSnapshot {
        channel_id: binding.channel_id,
        addon_id: binding.addon_id.clone(),
        binding_revision: binding.revision,
        profile_id: validated.profile.id,
        profile_revision: validated.profile.revision,
        installation: validated.profile.validated_installation,
        effective_settings: validated.effective_settings,
        contract: validated.contract,
    }))
}

pub(super) async fn candidate_in_transaction(
    tx: &mut Transaction<'_, Db>,
    channel_id: EntityId,
    addon_id: &str,
    profile_id: EntityId,
) -> Result<M<TeletextProfileCandidateSnapshot>> {
    if let M::Rejected(reason) = scripted_base_in_transaction(tx, channel_id, addon_id).await? {
        return Ok(M::Rejected(reason));
    }
    let validated = match validated_profile(tx, addon_id, profile_id).await? {
        M::Saved(validated) => validated,
        M::Rejected(reason) => return Ok(M::Rejected(reason)),
    };
    Ok(M::Saved(TeletextProfileCandidateSnapshot {
        channel_id,
        addon_id: addon_id.to_owned(),
        profile_id: validated.profile.id,
        profile_revision: validated.profile.revision,
        installation: validated.profile.validated_installation,
        effective_settings: validated.effective_settings,
        contract: validated.contract,
    }))
}

pub(super) async fn scripted_base_in_transaction(
    tx: &mut Transaction<'_, Db>,
    channel_id: EntityId,
    addon_id: &str,
) -> Result<M<TeletextScriptedBaseSelection>> {
    if !channel_exists(tx, channel_id).await? {
        return Ok(M::Rejected(R::MissingChannel));
    }
    let Some(binding) = load_binding(tx, channel_id, addon_id).await? else {
        return Ok(M::Rejected(R::MissingBinding));
    };
    Ok(M::Saved(TeletextScriptedBaseSelection {
        channel_id,
        addon_id: binding.addon_id,
        profile_id: binding.profile_id,
        enabled: binding.enabled,
    }))
}

struct ValidatedProfile {
    profile: TeletextProfile,
    effective_settings: Vec<TeletextProfileSetting>,
    contract: ersatzrs_domain::TeletextPageContract,
}

// Both base and candidate reads reuse package/schema/value admission, without
// granting an eligible candidate any enabled-binding or publication authority.
async fn validated_profile(
    tx: &mut Transaction<'_, Db>,
    addon_id: &str,
    profile_id: EntityId,
) -> Result<M<ValidatedProfile>> {
    let Some(profile) = load_profile(tx, profile_id).await? else {
        return Ok(M::Rejected(R::MissingProfile));
    };
    if profile.addon_id != addon_id {
        return Ok(M::Rejected(R::WrongAddon));
    }
    if profile.deleted {
        return Ok(M::Rejected(R::DeletedProfile));
    }
    if validate_teletext_profile_values(&profile.name, &profile.settings).is_err() {
        return Ok(M::Rejected(R::InvalidSettings));
    }
    let configuration = configuration_with_settings(tx, addon_id, Some(&profile.settings)).await?;
    match configuration.installation.availability {
        A::Configured => {}
        A::InvalidSettings => return Ok(M::Rejected(R::InvalidSettings)),
        _ => return Ok(M::Rejected(R::InstallationUnavailable)),
    }
    if configuration.installation.snapshot.as_ref() != Some(&profile.validated_installation) {
        return Ok(M::Rejected(R::Conflict));
    }
    let effective_settings = configuration
        .effective_settings
        .ok_or_else(|| decode_error("effective settings missing"))?;
    let contract = configuration
        .contract
        .ok_or_else(|| decode_error("teletext contract missing"))?;
    Ok(M::Saved(ValidatedProfile {
        profile,
        effective_settings,
        contract,
    }))
}

async fn profile_availability(
    tx: &mut Transaction<'_, Db>,
    profile: &TeletextProfile,
) -> Result<A> {
    if profile.deleted {
        return Ok(A::DeletedProfile);
    }
    if validate_teletext_profile_values(&profile.name, &profile.settings).is_err() {
        return Ok(A::InvalidSettings);
    }
    let current = configuration(tx, &profile.addon_id, Some(&profile.settings)).await?;
    if current.availability != A::Configured {
        return Ok(current.availability);
    }
    Ok(
        if current.snapshot.as_ref() == Some(&profile.validated_installation) {
            A::Configured
        } else {
            A::StaleInstallation
        },
    )
}

async fn channel_exists(tx: &mut Transaction<'_, Db>, id: EntityId) -> Result<bool> {
    sqlx::query_scalar(r#"SELECT EXISTS(SELECT 1 FROM "Channel" WHERE "Id" = ?)"#)
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .repository()
}

async fn dependent_revision_limit(tx: &mut Transaction<'_, Db>, id: EntityId) -> Result<bool> {
    sqlx::query_scalar(r#"SELECT EXISTS(SELECT 1 FROM "ChannelTeletextBinding" WHERE "ProfileId" = ? AND "Revision" = ?)"#)
        .bind(id).bind(i64::MAX).fetch_one(&mut **tx).await.repository()
}

async fn invalidate_bindings(tx: &mut Transaction<'_, Db>, id: EntityId) -> Result<u64> {
    Ok(sqlx::query(
        r#"UPDATE "ChannelTeletextBinding" SET "Revision" = "Revision" + 1 WHERE "ProfileId" = ?"#,
    )
    .bind(id)
    .execute(&mut **tx)
    .await
    .repository()?
    .rows_affected())
}

async fn write_profile(
    tx: &mut Transaction<'_, Db>,
    save: &TeletextProfileSave,
) -> Result<EntityId> {
    let token = &save.expected_installation;
    if let Some((id, _)) = save.existing {
        sqlx::query(r#"UPDATE "TeletextProfile" SET "Name" = ?, "Revision" = "Revision" + 1,
            "InstallationStateRevision" = ?, "InstallationVersion" = ?, "InstallationPackageSha256" = ?,
            "InstallationContentSha256" = ?, "InstallationManifestSha256" = ? WHERE "Id" = ?"#)
            .bind(&save.name).bind(&token.state_revision).bind(&token.version).bind(&token.package_sha256)
            .bind(&token.content_sha256).bind(&token.manifest_sha256).bind(id).execute(&mut **tx).await.repository()?;
        Ok(id)
    } else {
        let result = sqlx::query(r#"INSERT INTO "TeletextProfile" ("AddonId", "Name", "InstallationStateRevision",
            "InstallationVersion", "InstallationPackageSha256", "InstallationContentSha256", "InstallationManifestSha256")
            VALUES (?, ?, ?, ?, ?, ?, ?)"#)
            .bind(&save.addon_id).bind(&save.name).bind(&token.state_revision).bind(&token.version)
            .bind(&token.package_sha256).bind(&token.content_sha256).bind(&token.manifest_sha256)
            .execute(&mut **tx).await.repository()?;
        Ok(result.last_insert_rowid())
    }
}

async fn replace_settings(
    tx: &mut Transaction<'_, Db>,
    id: EntityId,
    settings: &[TeletextProfileSetting],
) -> Result<()> {
    sqlx::query(r#"DELETE FROM "TeletextProfileSetting" WHERE "ProfileId" = ?"#)
        .bind(id)
        .execute(&mut **tx)
        .await
        .repository()?;
    for setting in settings {
        let (kind, value, reference) = match &setting.value {
            TeletextProfileValue::Literal(value) => (0, Some(value.as_str()), None),
            TeletextProfileValue::SecretReference { kind, reference } => (
                match kind {
                    TeletextSecretReferenceKind::Environment => 1,
                    TeletextSecretReferenceKind::File => 2,
                },
                None,
                Some(reference.as_str()),
            ),
        };
        sqlx::query(r#"INSERT INTO "TeletextProfileSetting" ("ProfileId", "Key", "Kind", "Value", "Reference") VALUES (?, ?, ?, ?, ?)"#)
            .bind(id).bind(&setting.key).bind(kind).bind(value).bind(reference).execute(&mut **tx).await.repository()?;
    }
    Ok(())
}

async fn load_profile(
    tx: &mut Transaction<'_, Db>,
    id: EntityId,
) -> Result<Option<TeletextProfile>> {
    let row = sqlx::query(r#"SELECT * FROM "TeletextProfile" WHERE "Id" = ?"#)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .repository()?;
    match row {
        Some(row) => Ok(Some(profile_from_row(tx, &row).await?)),
        None => Ok(None),
    }
}

async fn profile_from_row(tx: &mut Transaction<'_, Db>, row: &DbRow) -> Result<TeletextProfile> {
    let id = row.try_get("Id").repository()?;
    let addon_id: String = row.try_get("AddonId").repository()?;
    let settings = sqlx::query(r#"SELECT "Key", "Kind", "Value", "Reference" FROM "TeletextProfileSetting" WHERE "ProfileId" = ? ORDER BY "Key""#)
        .bind(id).fetch_all(&mut **tx).await.repository()?.iter().map(setting_from_row).collect::<Result<_>>()?;
    Ok(TeletextProfile {
        id,
        addon_id: addon_id.clone(),
        name: row.try_get("Name").repository()?,
        revision: row.try_get("Revision").repository()?,
        deleted: row.try_get("IsDeleted").repository()?,
        settings,
        validated_installation: TeletextInstallationSnapshot {
            addon_id,
            state_revision: row.try_get("InstallationStateRevision").repository()?,
            version: row.try_get("InstallationVersion").repository()?,
            package_sha256: row.try_get("InstallationPackageSha256").repository()?,
            content_sha256: row.try_get("InstallationContentSha256").repository()?,
            manifest_sha256: row.try_get("InstallationManifestSha256").repository()?,
        },
    })
}

fn setting_from_row(row: &DbRow) -> Result<TeletextProfileSetting> {
    let kind: i64 = row.try_get("Kind").repository()?;
    let value = match kind {
        0 => TeletextProfileValue::Literal(row.try_get("Value").repository()?),
        1 | 2 => TeletextProfileValue::SecretReference {
            kind: if kind == 1 {
                TeletextSecretReferenceKind::Environment
            } else {
                TeletextSecretReferenceKind::File
            },
            reference: row.try_get("Reference").repository()?,
        },
        _ => return Err(decode_error("invalid setting kind")),
    };
    Ok(TeletextProfileSetting {
        key: row.try_get("Key").repository()?,
        value,
    })
}

fn binding_from_row(row: &DbRow) -> Result<ChannelTeletextBinding> {
    Ok(ChannelTeletextBinding {
        channel_id: row.try_get("ChannelId").repository()?,
        addon_id: row.try_get("AddonId").repository()?,
        profile_id: row.try_get("ProfileId").repository()?,
        enabled: row.try_get("Enabled").repository()?,
        revision: row.try_get("Revision").repository()?,
    })
}

async fn load_binding(
    tx: &mut Transaction<'_, Db>,
    channel_id: EntityId,
    addon_id: &str,
) -> Result<Option<ChannelTeletextBinding>> {
    sqlx::query(r#"SELECT * FROM "ChannelTeletextBinding" WHERE "ChannelId" = ? AND "AddonId" = ?"#)
        .bind(channel_id)
        .bind(addon_id)
        .fetch_optional(&mut **tx)
        .await
        .repository()?
        .as_ref()
        .map(binding_from_row)
        .transpose()
}

fn decode_error(value: &'static str) -> RepositoryError {
    RepositoryError::Decode {
        kind: "teletext profile configuration",
        value: value.to_owned(),
    }
}

#[cfg(test)]
#[path = "teletext_profiles_tests.rs"]
mod tests;
