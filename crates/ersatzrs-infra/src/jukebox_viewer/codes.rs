//! Operator edits to a published collection's numbered selections.
use super::{begin_write, valid_copy, DbPool, Result, ViewerEdition, ViewerError};
use serde::Serialize;
use sqlx::{Sqlite, SqliteConnection, Transaction};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct CodeIsland {
    pub name: String,
    pub first: u16,
    pub last: u16,
}
async fn islands(db: &mut SqliteConnection, collection: i64) -> Result<Vec<CodeIsland>> {
    Ok(sqlx::query_as("SELECT Name AS name,FirstCode AS first,LastCode AS last FROM JukeboxCodeIsland WHERE CollectionId=? ORDER BY FirstCode")
        .bind(collection).fetch_all(db).await?)
}
/// Read the reserved ranges in ascending selection order.
///
/// # Errors
/// Returns a storage error if reservations cannot be read.
pub async fn code_islands(pool: &DbPool, collection: i64) -> Result<Vec<CodeIsland>> {
    islands(&mut *pool.acquire().await?, collection).await
}

async fn edit(
    pool: &DbPool,
    collection: i64,
    generation: &str,
) -> Result<(Transaction<'static, Sqlite>, ViewerEdition)> {
    let mut tx = begin_write(pool).await?;
    let json: Option<String> = sqlx::query_scalar(
        "SELECT Document FROM JukeboxEdition WHERE CollectionId=? AND Generation=?",
    )
    .bind(collection)
    .bind(generation)
    .fetch_optional(&mut *tx)
    .await?;
    Ok((
        tx,
        serde_json::from_str(&json.ok_or(ViewerError::Changed)?)?,
    ))
}
async fn save(
    mut tx: Transaction<'_, Sqlite>,
    collection: i64,
    mut edition: ViewerEdition,
) -> Result<()> {
    edition.generation = Uuid::new_v4().to_string();
    sqlx::query("UPDATE JukeboxEdition SET Generation=?,Document=? WHERE CollectionId=?")
        .bind(&edition.generation)
        .bind(serde_json::to_string(&edition)?)
        .bind(collection)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
/// Reserve or update an inclusive range, keyed by its starting code.
///
/// # Errors
/// Rejects stale editions, invalid names and overlapping or out-of-range positions.
pub async fn save_island(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    island: CodeIsland,
) -> Result<()> {
    if !valid_copy(&island.name, 80)
        || island.first == 0
        || island.last > 999
        || island.first > island.last
    {
        return Err(ViewerError::Range);
    }
    let (mut tx, doc) = edit(pool, collection, generation).await?;
    if islands(&mut tx, collection)
        .await?
        .iter()
        .any(|i| i.first != island.first && i.first <= island.last && island.first <= i.last)
    {
        return Err(ViewerError::Range);
    }
    sqlx::query("INSERT INTO JukeboxCodeIsland(CollectionId,FirstCode,LastCode,Name) VALUES (?,?,?,?)
        ON CONFLICT(CollectionId,FirstCode) DO UPDATE SET LastCode=excluded.LastCode, Name=excluded.Name")
        .bind(collection).bind(island.first).bind(island.last).bind(island.name.trim()).execute(&mut *tx).await?;
    save(tx, collection, doc).await
}
/// Release a range while preserving every clip’s current position.
///
/// # Errors
/// Rejects missing reservations, stale edits and failed writes.
pub async fn delete_island(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    first: u16,
) -> Result<()> {
    let (mut tx, doc) = edit(pool, collection, generation).await?;
    let row = sqlx::query("DELETE FROM JukeboxCodeIsland WHERE CollectionId=? AND FirstCode=?")
        .bind(collection)
        .bind(first)
        .execute(&mut *tx)
        .await?;
    if row.rows_affected() == 0 {
        return Err(ViewerError::Changed);
    }
    save(tx, collection, doc).await
}
/// Move selected videos to consecutive positions in the supplied editor order.
///
/// # Errors
/// Rejects stale edits, occupied positions, invalid selections and range overflow.
pub async fn renumber(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    media_ids: &[i64],
    start: u16,
) -> Result<()> {
    let len = u16::try_from(media_ids.len()).map_err(|_| ViewerError::Range)?;
    if len == 0 || start == 0 || start > 999 || len > 1000 - start {
        return Err(ViewerError::Range);
    }
    let end = start + len - 1;
    let (mut tx, mut doc) = edit(pool, collection, generation).await?;
    if islands(&mut tx, collection)
        .await?
        .iter()
        .any(|i| i.first <= end && start <= i.last && (start < i.first || end > i.last))
    {
        return Err(ViewerError::Range);
    }
    let targets: BTreeMap<_, _> = (start..=end)
        .zip(media_ids)
        .map(|(n, &id)| (id, format!("{n:03}")))
        .collect();
    let occupied: BTreeSet<_> = targets.values().cloned().collect();
    let mut changed = 0;
    for entry in &mut doc.entries {
        if let Some(code) = targets.get(&entry.media_item_id) {
            entry.code.clone_from(code);
            changed += 1;
        } else if occupied.contains(&entry.code) {
            return Err(ViewerError::Occupied);
        }
    }
    if changed != media_ids.len() {
        return Err(ViewerError::Invalid(
            "Select unique videos from this edition.",
        ));
    }
    doc.entries.sort_by(|a, b| a.code.cmp(&b.code));
    save(tx, collection, doc).await
}

/// Rearrange occupied positions together, leaving every other code and every
/// unoccupied reservation intact. Source codes belong to the displayed edition.
///
/// # Errors
/// Rejects stale generations, missing clips and non-permutations.
pub async fn rearrange_codes(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    moves: &[(u16, u16)],
) -> Result<()> {
    let invalid = ViewerError::Invalid("Expected a permutation of occupied clip codes.");
    if !(2..=999).contains(&moves.len()) {
        return Err(invalid);
    }
    let mut targets = BTreeMap::new();
    let mut destinations = BTreeSet::new();
    for &(from, to) in moves {
        if !(1..=999).contains(&from)
            || targets.insert(from, to).is_some()
            || !destinations.insert(to)
        {
            return Err(invalid);
        }
    }
    if !targets.keys().eq(destinations.iter()) {
        return Err(invalid);
    }
    apply_code_draft(pool, collection, generation, moves).await
}

/// Commit explicit code edits (including free positions) as a single edition.
/// The client can name only original codes, never supply replacement media.
///
/// # Errors
/// Rejects stale generations, unknown or duplicate sources, collisions and invalid codes.
pub async fn apply_code_draft(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    moves: &[(u16, u16)],
) -> Result<()> {
    let invalid = ViewerError::Invalid("Invalid clip code draft.");
    if !(1..=999).contains(&moves.len()) {
        return Err(invalid);
    }
    let mut targets = BTreeMap::new();
    for &(from, to) in moves {
        if !(1..=999).contains(&from)
            || !(1..=999).contains(&to)
            || targets.insert(from, to).is_some()
        {
            return Err(invalid);
        }
    }
    let (tx, mut doc) = edit(pool, collection, generation).await?;
    let mut used = BTreeSet::new();
    for entry in &mut doc.entries {
        let current = entry
            .code
            .parse::<u16>()
            .map_err(|_| ViewerError::Changed)?;
        if let Some(to) = targets.remove(&current) {
            entry.code = format!("{to:03}");
        }
        if !used.insert(entry.code.clone()) {
            return Err(ViewerError::Occupied);
        }
    }
    if !targets.is_empty() {
        return Err(invalid);
    }
    if moves.iter().all(|(from, to)| from == to) {
        return Ok(());
    }
    doc.entries.sort_by(|a, b| a.code.cmp(&b.code));
    save(tx, collection, doc).await
}

/// Exchange two occupied positions as an explicit operator action, including
/// when every position is filled. Both sides are saved in one new edition.
///
/// # Errors
/// Rejects missing selections, stale edits and positions outside the collection.
pub async fn swap_codes(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    media_id: i64,
    destination: u16,
) -> Result<()> {
    if !(1..=999).contains(&destination) {
        return Err(ViewerError::Range);
    }
    let (tx, mut doc) = edit(pool, collection, generation).await?;
    let target = format!("{destination:03}");
    let from = doc
        .entries
        .iter()
        .position(|e| e.media_item_id == media_id)
        .ok_or(ViewerError::Changed)?;
    let to = doc
        .entries
        .iter()
        .position(|e| e.code == target)
        .ok_or(ViewerError::Invalid("Choose an occupied code to swap."))?;
    let previous = std::mem::replace(&mut doc.entries[from].code, target);
    doc.entries[to].code = previous;
    doc.entries.sort_by(|a, b| a.code.cmp(&b.code));
    save(tx, collection, doc).await
}
