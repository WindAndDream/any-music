use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use uuid::Uuid;

use crate::{
    domain::{
        library::{
            LOCAL_MUSIC_LIBRARY_SCHEMA_VERSION, LibraryImportCounts, LibrarySettings,
            LibrarySnapshot, PlaybackHistoryEntry, ValidatedHistoryUpsert, ValidatedLibraryImport,
            ValidatedSettingsPatch,
        },
        normalization::disambiguate_playlist_name,
        playlist::{MAX_PLAYLIST_NAME_UTF16, PlaylistDetail},
        track::{
            CustomGraphError, CustomTrackSourceCredit, LibraryTrackRecord, LibraryUserProfile,
            PublishedCustomTrackAsset, SegmentRecipe, Track, TrackAcquisition, TrackArtist,
            TrackMediaKind, TrackSourceReference, TrackStatistics, ValidatedTrackUpsert,
            validate_custom_track_graph,
        },
    },
    repository::{
        LibraryRepository, RepoError,
        sqlite::{
            SqliteStore,
            migrations::{DEFAULT_HISTORY_LIMIT, current_time_ms},
            user_repo::{
                bump_library_revision, effective_display_name, ensure_active_user,
                read_active_user, trim_playback_history,
            },
        },
    },
};

impl LibraryRepository for SqliteStore {
    async fn get_library_revision(&self, owner_id: String) -> Result<i64, RepoError> {
        self.read(move |conn| {
            let user = read_active_user(conn, &owner_id)?;
            Ok(user.map_or(1, |row| row.library_revision))
        })
        .await
    }

    async fn get_library_snapshot(&self, owner_id: String) -> Result<LibrarySnapshot, RepoError> {
        self.read(move |conn| {
            let user = read_active_user(conn, &owner_id)?;
            let (display_name, revision, history_limit) = match user {
                Some(row) => (
                    effective_display_name(&row.display_name),
                    row.library_revision,
                    row.history_limit,
                ),
                None => (effective_display_name(""), 1, DEFAULT_HISTORY_LIMIT),
            };

            let tracks = load_all_tracks(conn, &owner_id)?;
            let playlists = load_all_playlists(conn, &owner_id)?;
            let history = load_all_history(conn, &owner_id)?;
            let custom_tracks = load_all_custom_tracks(conn, &owner_id, &display_name)?;

            Ok(LibrarySnapshot {
                schema_version: LOCAL_MUSIC_LIBRARY_SCHEMA_VERSION,
                revision,
                profile: LibraryUserProfile {
                    id: owner_id,
                    display_name,
                },
                settings: LibrarySettings { history_limit },
                tracks,
                playlists,
                history,
                custom_tracks,
            })
        })
        .await
    }

    async fn upsert_track(
        &self,
        owner_id: String,
        upsert: ValidatedTrackUpsert,
        max_tracks: i64,
    ) -> Result<(LibraryTrackRecord, Option<PublishedCustomTrackAsset>, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let existing_added_ms: Option<i64> = tx
                .query_row(
                    "SELECT added_at_ms FROM tracks WHERE owner_id = ?1 AND track_id = ?2",
                    params![&owner_id, &upsert.track.id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?;

            if existing_added_ms.is_none() {
                let count: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM tracks WHERE owner_id = ?1",
                        [&owner_id],
                        |row| row.get(0),
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                if count >= max_tracks {
                    return Err(RepoError::LimitExceeded);
                }
            }

            if let Some(asset) = &upsert.custom_track {
                let mut all_track_ids = load_owner_track_ids_tx(&tx, &owner_id)?;
                all_track_ids.insert(upsert.track.id.clone());
                let mut recipes = load_owner_custom_recipes_tx(&tx, &owner_id)?;
                recipes.insert(asset.track_id.clone(), asset.recipe.clone());
                validate_custom_track_graph(&all_track_ids, &recipes).map_err(map_graph_error)?;
            }

            let added_at_ms = upsert.added_at_ms.or(existing_added_ms).unwrap_or(now_ms);
            upsert_track_row(&tx, &owner_id, &upsert, added_at_ms, now_ms)?;

            if let Some(asset) = &upsert.custom_track {
                upsert_custom_track_row(&tx, &owner_id, asset)?;
            } else {
                tx.execute(
                    "DELETE FROM custom_tracks WHERE owner_id = ?1 AND track_id = ?2",
                    params![&owner_id, &upsert.track.id],
                )
                .map_err(|_| RepoError::WriteFailed)?;
            }

            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;

            let record = LibraryTrackRecord {
                track: upsert.track,
                custom_name: upsert.custom_name,
                favorited_at_ms: upsert.favorited_at_ms,
                added_at_ms,
                updated_at_ms: now_ms,
            };
            Ok((record, upsert.custom_track, library_revision))
        })
        .await
    }

    async fn delete_track(&self, owner_id: String, track_id: String) -> Result<i64, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM tracks WHERE owner_id = ?1 AND track_id = ?2",
                    params![&owner_id, &track_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?;
            if exists.is_none() {
                return Err(RepoError::NotFound);
            }

            let recipes = load_owner_custom_recipes_tx(&tx, &owner_id)?;
            let referenced = recipes.iter().any(|(custom_id, segments)| {
                custom_id != &track_id
                    && segments
                        .iter()
                        .any(|segment| segment.source_track_id == track_id)
            });
            if referenced {
                return Err(RepoError::TrackReferencedByCustomTrack);
            }

            tx.execute(
                "DELETE FROM tracks WHERE owner_id = ?1 AND track_id = ?2",
                params![&owner_id, &track_id],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(library_revision)
        })
        .await
    }

    async fn import_library(
        &self,
        owner_id: String,
        import: ValidatedLibraryImport,
        max_tracks: i64,
        max_playlists: i64,
    ) -> Result<(LibraryImportCounts, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            let user = ensure_active_user(&tx, &owner_id, now_ms)?;

            if let Some(display_name) = &import.display_name
                && user.display_name.trim().is_empty()
            {
                tx.execute(
                    "UPDATE users SET display_name = ?2 WHERE id = ?1",
                    params![&owner_id, display_name],
                )
                .map_err(|_| RepoError::WriteFailed)?;
            }

            let effective_history_limit = if let Some(limit) = import.history_limit {
                tx.execute(
                    "UPDATE users SET history_limit = ?2 WHERE id = ?1",
                    params![&owner_id, limit],
                )
                .map_err(|_| RepoError::WriteFailed)?;
                limit
            } else {
                user.history_limit
            };

            // Load existing tracks to compute quota, preserve added/favorited timestamps, and check refs.
            let mut track_meta: HashMap<String, (TrackMediaKind, i64, Option<i64>)> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT track_id, media_kind, added_at_ms, favorited_at_ms
                         FROM tracks
                         WHERE owner_id = ?1",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                let rows = stmt
                    .query_map([&owner_id], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, Option<i64>>(3)?,
                        ))
                    })
                    .map_err(|_| RepoError::WriteFailed)?;
                let mut map = HashMap::new();
                for row in rows {
                    let (id, kind_str, added, fav) = row.map_err(|_| RepoError::WriteFailed)?;
                    let kind = TrackMediaKind::from_db(&kind_str).ok_or(RepoError::WriteFailed)?;
                    map.insert(id, (kind, added, fav));
                }
                map
            };

            let new_track_count = import
                .tracks
                .iter()
                .filter(|item| !track_meta.contains_key(&item.track.id))
                .count();
            if track_meta.len() + new_track_count > max_tracks as usize {
                return Err(RepoError::LimitExceeded);
            }

            for item in &import.tracks {
                let existing = track_meta.get(&item.track.id).copied();
                let added_at_ms = existing
                    .map(|(_, existing_added, _)| existing_added)
                    .or(item.added_at_ms)
                    .unwrap_or(now_ms);
                let favorited_at_ms = match (existing.and_then(|(_, _, fav)| fav), item.favorited_at_ms)
                {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (Some(a), None) => Some(a),
                    (None, b) => b,
                };
                let merged = ValidatedTrackUpsert {
                    track: item.track.clone(),
                    custom_name: item.custom_name.clone(),
                    favorited_at_ms,
                    added_at_ms: Some(added_at_ms),
                    custom_track: None,
                };
                upsert_track_row(&tx, &owner_id, &merged, added_at_ms, now_ms)?;
                track_meta.insert(
                    item.track.id.clone(),
                    (item.track.source.media_kind, added_at_ms, favorited_at_ms),
                );
            }

            let all_track_ids: HashSet<String> = track_meta.keys().cloned().collect();
            let mut combined_recipes = load_owner_custom_recipes_tx(&tx, &owner_id)?;
            for asset in &import.custom_tracks {
                match track_meta.get(&asset.track_id) {
                    Some((TrackMediaKind::Custom, _, _)) => {}
                    _ => return Err(RepoError::InvalidCustomTrackBinding),
                }
                combined_recipes.insert(asset.track_id.clone(), asset.recipe.clone());
            }
            validate_custom_track_graph(&all_track_ids, &combined_recipes)
                .map_err(map_graph_error)?;
            for asset in &import.custom_tracks {
                upsert_custom_track_row(&tx, &owner_id, asset)?;
            }

            // Playlists: enforce quota, validate track refs, disambiguate duplicate names.
            let (mut existing_playlist_ids, mut existing_name_keys, mut next_sort_order) = {
                let mut stmt = tx
                    .prepare(
                        "SELECT id, name_normalized, sort_order
                         FROM playlists
                         WHERE owner_id = ?1",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                let rows = stmt
                    .query_map([&owner_id], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    })
                    .map_err(|_| RepoError::WriteFailed)?;
                let mut ids = HashSet::new();
                let mut names = HashSet::new();
                let mut max_order: Option<i64> = None;
                for row in rows {
                    let (id, norm, order) = row.map_err(|_| RepoError::WriteFailed)?;
                    ids.insert(id);
                    names.insert(norm);
                    max_order = Some(max_order.map_or(order, |cur| cur.max(order)));
                }
                (ids, names, max_order.map_or(0, |v| v + 1))
            };

            if existing_playlist_ids.len() + import.playlists.len() > max_playlists as usize {
                return Err(RepoError::LimitExceeded);
            }

            for playlist in &import.playlists {
                for track_id in &playlist.track_ids {
                    if !all_track_ids.contains(track_id) {
                        return Err(RepoError::MissingTrackReference);
                    }
                }
                let (name, name_normalized) = disambiguate_playlist_name(
                    &playlist.name,
                    &existing_name_keys,
                    MAX_PLAYLIST_NAME_UTF16,
                )
                .ok_or(RepoError::LimitExceeded)?;
                existing_name_keys.insert(name_normalized.clone());

                let playlist_id = match &playlist.id {
                    Some(candidate) if !existing_playlist_ids.contains(candidate) => {
                        candidate.clone()
                    }
                    _ => loop {
                        let generated = format!("playlist:{}", Uuid::new_v4());
                        if !existing_playlist_ids.contains(&generated) {
                            break generated;
                        }
                    },
                };
                existing_playlist_ids.insert(playlist_id.clone());

                let created_at_ms = playlist.created_at_ms.unwrap_or(now_ms);
                let updated_at_ms = playlist.updated_at_ms.unwrap_or(created_at_ms);

                tx.execute(
                    "INSERT INTO playlists (
                        owner_id, id, sort_order, name, name_normalized,
                        description, cover_ref, revision, created_at_ms, updated_at_ms
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9)",
                    params![
                        &owner_id,
                        &playlist_id,
                        next_sort_order,
                        &name,
                        &name_normalized,
                        &playlist.description,
                        &playlist.cover_id,
                        created_at_ms,
                        updated_at_ms,
                    ],
                )
                .map_err(|_| RepoError::WriteFailed)?;
                next_sort_order += 1;

                let mut insert_pt = tx
                    .prepare(
                        "INSERT INTO playlist_tracks (owner_id, playlist_id, track_id, position, added_at_ms)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                for (position, track_id) in playlist.track_ids.iter().enumerate() {
                    insert_pt
                        .execute(params![
                            &owner_id,
                            &playlist_id,
                            track_id,
                            position as i64,
                            created_at_ms,
                        ])
                        .map_err(|_| RepoError::WriteFailed)?;
                }
            }

            // History: validate track refs, consolidate with existing rows, and trim to limit.
            for entry in &import.history {
                if !all_track_ids.contains(&entry.track_id) {
                    return Err(RepoError::MissingTrackReference);
                }
                let existing: Option<PlaybackHistoryEntry> = tx
                    .query_row(
                        "SELECT entry_id, started_at_ms, updated_at_ms, position_ms, duration_ms,
                                completed, completed_at_ms, play_count, custom_track_version
                         FROM playback_history
                         WHERE owner_id = ?1 AND track_id = ?2",
                        params![&owner_id, &entry.track_id],
                        |row| {
                            Ok(PlaybackHistoryEntry {
                                id: row.get(0)?,
                                track_id: entry.track_id.clone(),
                                started_at_ms: row.get(1)?,
                                updated_at_ms: row.get(2)?,
                                position_ms: row.get(3)?,
                                duration_ms: row.get(4)?,
                                completed: row.get::<_, i64>(5)? != 0,
                                completed_at_ms: row.get(6)?,
                                play_count: row.get(7)?,
                                custom_track_version: row.get(8)?,
                            })
                        },
                    )
                    .optional()
                    .map_err(|_| RepoError::WriteFailed)?;

                let merged = match existing {
                    Some(prev) => {
                        let combined_plays = prev.play_count.saturating_add(entry.play_count);
                        if prev.updated_at_ms >= entry.updated_at_ms {
                            PlaybackHistoryEntry {
                                play_count: combined_plays,
                                ..prev
                            }
                        } else {
                            PlaybackHistoryEntry {
                                id: entry
                                    .id
                                    .clone()
                                    .unwrap_or_else(|| format!("history:{}", Uuid::new_v4())),
                                track_id: entry.track_id.clone(),
                                started_at_ms: entry.started_at_ms,
                                updated_at_ms: entry.updated_at_ms,
                                position_ms: entry.position_ms,
                                duration_ms: entry.duration_ms,
                                completed: entry.completed,
                                completed_at_ms: entry.completed_at_ms,
                                play_count: combined_plays,
                                custom_track_version: entry.custom_track_version,
                            }
                        }
                    }
                    None => PlaybackHistoryEntry {
                        id: entry
                            .id
                            .clone()
                            .unwrap_or_else(|| format!("history:{}", Uuid::new_v4())),
                        track_id: entry.track_id.clone(),
                        started_at_ms: entry.started_at_ms,
                        updated_at_ms: entry.updated_at_ms,
                        position_ms: entry.position_ms,
                        duration_ms: entry.duration_ms,
                        completed: entry.completed,
                        completed_at_ms: entry.completed_at_ms,
                        play_count: entry.play_count,
                        custom_track_version: entry.custom_track_version,
                    },
                };
                upsert_history_row(&tx, &owner_id, &merged)?;
            }

            trim_playback_history(&tx, &owner_id, effective_history_limit)?;
            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;

            Ok((
                LibraryImportCounts {
                    tracks: import.tracks.len(),
                    custom_tracks: import.custom_tracks.len(),
                    playlists: import.playlists.len(),
                    history: import.history.len(),
                },
                library_revision,
            ))
        })
        .await
    }

    async fn upsert_history(
        &self,
        owner_id: String,
        entry: ValidatedHistoryUpsert,
    ) -> Result<(PlaybackHistoryEntry, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            let user = ensure_active_user(&tx, &owner_id, now_ms)?;

            let track_exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM tracks WHERE owner_id = ?1 AND track_id = ?2",
                    params![&owner_id, &entry.track_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?;
            if track_exists.is_none() {
                return Err(RepoError::NotFound);
            }

            let entry_id = entry
                .id
                .unwrap_or_else(|| format!("history:{}", Uuid::new_v4()));
            let committed = PlaybackHistoryEntry {
                id: entry_id,
                track_id: entry.track_id,
                started_at_ms: entry.started_at_ms,
                updated_at_ms: entry.updated_at_ms,
                position_ms: entry.position_ms,
                duration_ms: entry.duration_ms,
                completed: entry.completed,
                completed_at_ms: entry.completed_at_ms,
                play_count: entry.play_count,
                custom_track_version: entry.custom_track_version,
            };

            upsert_history_row(&tx, &owner_id, &committed)?;
            trim_playback_history(&tx, &owner_id, user.history_limit)?;
            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok((committed, library_revision))
        })
        .await
    }

    async fn clear_history(&self, owner_id: String) -> Result<(usize, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;
            let cleared = tx
                .execute(
                    "DELETE FROM playback_history WHERE owner_id = ?1",
                    [&owner_id],
                )
                .map_err(|_| RepoError::WriteFailed)?;
            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok((cleared, library_revision))
        })
        .await
    }

    async fn update_settings(
        &self,
        owner_id: String,
        patch: ValidatedSettingsPatch,
    ) -> Result<(LibraryUserProfile, LibrarySettings, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            let user = ensure_active_user(&tx, &owner_id, now_ms)?;
            let next_history_limit = patch.history_limit.unwrap_or(user.history_limit);
            let next_display_name = patch
                .display_name
                .clone()
                .unwrap_or_else(|| effective_display_name(&user.display_name));

            if let Some(limit) = patch.history_limit {
                tx.execute(
                    "UPDATE users SET history_limit = ?2 WHERE id = ?1",
                    params![&owner_id, limit],
                )
                .map_err(|_| RepoError::WriteFailed)?;
                trim_playback_history(&tx, &owner_id, limit)?;
            }

            if let Some(display_name) = &patch.display_name {
                tx.execute(
                    "UPDATE users SET display_name = ?2 WHERE id = ?1",
                    params![&owner_id, display_name],
                )
                .map_err(|_| RepoError::WriteFailed)?;

                // Sync creator snapshot & artist label on custom tracks authored by this user.
                let custom_rows: Vec<(String, Option<String>)> = {
                    let mut stmt = tx
                        .prepare(
                            "SELECT track_id, creator_json FROM custom_tracks WHERE owner_id = ?1",
                        )
                        .map_err(|_| RepoError::WriteFailed)?;
                    let rows = stmt
                        .query_map([&owner_id], |row| Ok((row.get(0)?, row.get(1)?)))
                        .map_err(|_| RepoError::WriteFailed)?;
                    rows.collect::<rusqlite::Result<Vec<_>>>()
                        .map_err(|_| RepoError::WriteFailed)?
                };

                let updated_creator = LibraryUserProfile {
                    id: owner_id.clone(),
                    display_name: display_name.clone(),
                };
                let creator_json =
                    serde_json::to_string(&updated_creator).map_err(|_| RepoError::WriteFailed)?;
                let artists_json = serde_json::to_string(&[TrackArtist {
                    id: Some(owner_id.clone()),
                    name: display_name.clone(),
                }])
                .map_err(|_| RepoError::WriteFailed)?;

                for (track_id, raw_creator) in custom_rows {
                    let is_owned_creator = raw_creator
                        .as_deref()
                        .and_then(|json| serde_json::from_str::<LibraryUserProfile>(json).ok())
                        .is_none_or(|creator| creator.id == owner_id);
                    if !is_owned_creator {
                        continue;
                    }
                    tx.execute(
                        "UPDATE custom_tracks SET creator_json = ?3
                         WHERE owner_id = ?1 AND track_id = ?2",
                        params![&owner_id, &track_id, &creator_json],
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                    tx.execute(
                        "UPDATE tracks SET artists_json = ?3, updated_at_ms = ?4
                         WHERE owner_id = ?1 AND track_id = ?2",
                        params![&owner_id, &track_id, &artists_json, now_ms],
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                }
            }

            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok((
                LibraryUserProfile {
                    id: owner_id,
                    display_name: next_display_name,
                },
                LibrarySettings {
                    history_limit: next_history_limit,
                },
                library_revision,
            ))
        })
        .await
    }
}

fn upsert_track_row(
    tx: &Transaction<'_>,
    owner_id: &str,
    upsert: &ValidatedTrackUpsert,
    added_at_ms: i64,
    updated_at_ms: i64,
) -> Result<(), RepoError> {
    let artists_json =
        serde_json::to_string(&upsert.track.artists).map_err(|_| RepoError::WriteFailed)?;
    let source_tags_json =
        serde_json::to_string(&upsert.track.source_tags).map_err(|_| RepoError::WriteFailed)?;
    let statistics_json = upsert
        .track
        .statistics
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| RepoError::WriteFailed)?;
    let acquisition_json = upsert
        .track
        .acquisition
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| RepoError::WriteFailed)?;

    tx.execute(
        "INSERT INTO tracks (
            owner_id, track_id, plugin_id, media_kind, resource_id, part_id, page_url,
            title, custom_name, artwork_url, duration_ms, source_duration_ms, published_at_ms,
            description, artists_json, source_tags_json, statistics_json, acquisition_json,
            favorited_at_ms, added_at_ms, updated_at_ms
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7,
            ?8, ?9, ?10, ?11, ?12, ?13,
            ?14, ?15, ?16, ?17, ?18,
            ?19, ?20, ?21
         )
         ON CONFLICT (owner_id, track_id) DO UPDATE SET
            plugin_id = excluded.plugin_id,
            media_kind = excluded.media_kind,
            resource_id = excluded.resource_id,
            part_id = excluded.part_id,
            page_url = excluded.page_url,
            title = excluded.title,
            custom_name = excluded.custom_name,
            artwork_url = excluded.artwork_url,
            duration_ms = excluded.duration_ms,
            source_duration_ms = excluded.source_duration_ms,
            published_at_ms = excluded.published_at_ms,
            description = excluded.description,
            artists_json = excluded.artists_json,
            source_tags_json = excluded.source_tags_json,
            statistics_json = excluded.statistics_json,
            acquisition_json = excluded.acquisition_json,
            favorited_at_ms = excluded.favorited_at_ms,
            added_at_ms = excluded.added_at_ms,
            updated_at_ms = excluded.updated_at_ms",
        params![
            owner_id,
            &upsert.track.id,
            &upsert.track.source.plugin_id,
            upsert.track.source.media_kind.as_str(),
            &upsert.track.source.resource_id,
            &upsert.track.source.part_id,
            &upsert.track.source.page_url,
            &upsert.track.title,
            &upsert.custom_name,
            &upsert.track.artwork_url,
            upsert.track.duration_ms,
            upsert.track.source_duration_ms,
            upsert.track.published_at_ms,
            &upsert.track.description,
            artists_json,
            source_tags_json,
            statistics_json,
            acquisition_json,
            upsert.favorited_at_ms,
            added_at_ms,
            updated_at_ms,
        ],
    )
    .map_err(|_| RepoError::WriteFailed)?;
    Ok(())
}

fn upsert_custom_track_row(
    tx: &Transaction<'_>,
    owner_id: &str,
    asset: &PublishedCustomTrackAsset,
) -> Result<(), RepoError> {
    let recipe_json = serde_json::to_string(&asset.recipe).map_err(|_| RepoError::WriteFailed)?;
    let creator_json = serde_json::to_string(&asset.creator).map_err(|_| RepoError::WriteFailed)?;
    let credits_json =
        serde_json::to_string(&asset.source_credits).map_err(|_| RepoError::WriteFailed)?;

    tx.execute(
        "INSERT INTO custom_tracks (
            owner_id, track_id, version, recipe_json, creator_json, source_credits_json, created_at_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (owner_id, track_id) DO UPDATE SET
            version = excluded.version,
            recipe_json = excluded.recipe_json,
            creator_json = excluded.creator_json,
            source_credits_json = excluded.source_credits_json,
            created_at_ms = excluded.created_at_ms",
        params![
            owner_id,
            &asset.track_id,
            asset.version,
            recipe_json,
            creator_json,
            credits_json,
            asset.created_at_ms,
        ],
    )
    .map_err(|_| RepoError::WriteFailed)?;
    Ok(())
}

fn upsert_history_row(
    tx: &Transaction<'_>,
    owner_id: &str,
    entry: &PlaybackHistoryEntry,
) -> Result<(), RepoError> {
    tx.execute(
        "INSERT INTO playback_history (
            owner_id, track_id, entry_id, started_at_ms, updated_at_ms,
            position_ms, duration_ms, completed, completed_at_ms, play_count, custom_track_version
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (owner_id, track_id) DO UPDATE SET
            entry_id = excluded.entry_id,
            started_at_ms = excluded.started_at_ms,
            updated_at_ms = excluded.updated_at_ms,
            position_ms = excluded.position_ms,
            duration_ms = excluded.duration_ms,
            completed = excluded.completed,
            completed_at_ms = excluded.completed_at_ms,
            play_count = excluded.play_count,
            custom_track_version = excluded.custom_track_version",
        params![
            owner_id,
            &entry.track_id,
            &entry.id,
            entry.started_at_ms,
            entry.updated_at_ms,
            entry.position_ms,
            entry.duration_ms,
            i64::from(entry.completed),
            entry.completed_at_ms,
            entry.play_count,
            entry.custom_track_version,
        ],
    )
    .map_err(|_| RepoError::WriteFailed)?;
    Ok(())
}

fn load_owner_track_ids_tx(
    tx: &Transaction<'_>,
    owner_id: &str,
) -> Result<HashSet<String>, RepoError> {
    let mut stmt = tx
        .prepare("SELECT track_id FROM tracks WHERE owner_id = ?1")
        .map_err(|_| RepoError::WriteFailed)?;
    let rows = stmt
        .query_map([owner_id], |row| row.get::<_, String>(0))
        .map_err(|_| RepoError::WriteFailed)?;
    rows.collect::<rusqlite::Result<HashSet<_>>>()
        .map_err(|_| RepoError::WriteFailed)
}

fn load_owner_custom_recipes_tx(
    tx: &Transaction<'_>,
    owner_id: &str,
) -> Result<HashMap<String, Vec<SegmentRecipe>>, RepoError> {
    let mut stmt = tx
        .prepare("SELECT track_id, recipe_json FROM custom_tracks WHERE owner_id = ?1")
        .map_err(|_| RepoError::WriteFailed)?;
    let rows = stmt
        .query_map([owner_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|_| RepoError::WriteFailed)?;
    let mut recipes = HashMap::new();
    for row in rows {
        let (track_id, recipe_json) = row.map_err(|_| RepoError::WriteFailed)?;
        let segments: Vec<SegmentRecipe> =
            serde_json::from_str(&recipe_json).map_err(|_| RepoError::WriteFailed)?;
        recipes.insert(track_id, segments);
    }
    Ok(recipes)
}

fn load_all_tracks(
    conn: &Connection,
    owner_id: &str,
) -> Result<Vec<LibraryTrackRecord>, RepoError> {
    let mut stmt = conn
        .prepare(
            "SELECT track_id, plugin_id, media_kind, resource_id, part_id, page_url,
                    title, custom_name, artwork_url, duration_ms, source_duration_ms,
                    published_at_ms, description, artists_json, source_tags_json,
                    statistics_json, acquisition_json, favorited_at_ms, added_at_ms, updated_at_ms
             FROM tracks
             WHERE owner_id = ?1
             ORDER BY updated_at_ms DESC, added_at_ms DESC, track_id ASC",
        )
        .map_err(|_| RepoError::ReadFailed)?;
    let rows = stmt
        .query_map([owner_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, Option<i64>>(10)?,
                row.get::<_, Option<i64>>(11)?,
                row.get::<_, Option<String>>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, String>(14)?,
                row.get::<_, Option<String>>(15)?,
                row.get::<_, Option<String>>(16)?,
                row.get::<_, Option<i64>>(17)?,
                row.get::<_, i64>(18)?,
                row.get::<_, i64>(19)?,
            ))
        })
        .map_err(|_| RepoError::ReadFailed)?;

    let mut result = Vec::new();
    for row in rows {
        let (
            track_id,
            plugin_id,
            media_kind_str,
            resource_id,
            part_id,
            page_url,
            title,
            custom_name,
            artwork_url,
            duration_ms,
            source_duration_ms,
            published_at_ms,
            description,
            artists_json,
            source_tags_json,
            statistics_json,
            acquisition_json,
            favorited_at_ms,
            added_at_ms,
            updated_at_ms,
        ) = row.map_err(|_| RepoError::ReadFailed)?;
        let media_kind = TrackMediaKind::from_db(&media_kind_str).ok_or(RepoError::ReadFailed)?;
        let artists: Vec<TrackArtist> =
            serde_json::from_str(&artists_json).map_err(|_| RepoError::ReadFailed)?;
        let source_tags: Vec<String> =
            serde_json::from_str(&source_tags_json).map_err(|_| RepoError::ReadFailed)?;
        let statistics: Option<TrackStatistics> = statistics_json
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|_| RepoError::ReadFailed)?;
        let acquisition: Option<TrackAcquisition> = acquisition_json
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|_| RepoError::ReadFailed)?;
        result.push(LibraryTrackRecord {
            track: Track {
                id: track_id,
                title,
                artists,
                artwork_url,
                duration_ms,
                source_duration_ms,
                published_at_ms,
                description,
                source_tags,
                statistics,
                source: TrackSourceReference {
                    plugin_id,
                    media_kind,
                    resource_id,
                    part_id,
                    page_url,
                },
                acquisition,
            },
            custom_name,
            favorited_at_ms,
            added_at_ms,
            updated_at_ms,
        });
    }
    Ok(result)
}

fn load_all_playlists(conn: &Connection, owner_id: &str) -> Result<Vec<PlaylistDetail>, RepoError> {
    let mut track_map: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut pt_stmt = conn
            .prepare(
                "SELECT playlist_id, track_id
                 FROM playlist_tracks
                 WHERE owner_id = ?1
                 ORDER BY playlist_id ASC, position ASC, track_id ASC",
            )
            .map_err(|_| RepoError::ReadFailed)?;
        let rows = pt_stmt
            .query_map([owner_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|_| RepoError::ReadFailed)?;
        for row in rows {
            let (playlist_id, track_id) = row.map_err(|_| RepoError::ReadFailed)?;
            track_map.entry(playlist_id).or_default().push(track_id);
        }
    }

    let mut stmt = conn
        .prepare(
            "SELECT id, name, description, cover_ref, revision, created_at_ms, updated_at_ms
             FROM playlists
             WHERE owner_id = ?1
             ORDER BY sort_order ASC, created_at_ms ASC, id ASC",
        )
        .map_err(|_| RepoError::ReadFailed)?;
    let rows = stmt
        .query_map([owner_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })
        .map_err(|_| RepoError::ReadFailed)?;

    let mut playlists = Vec::new();
    for row in rows {
        let (id, name, description, cover_id, revision, created_at_ms, updated_at_ms) =
            row.map_err(|_| RepoError::ReadFailed)?;
        let track_ids = track_map.remove(&id).unwrap_or_default();
        playlists.push(PlaylistDetail {
            id,
            name,
            description,
            cover_id,
            track_ids,
            revision,
            created_at_ms,
            updated_at_ms,
        });
    }
    Ok(playlists)
}

fn load_all_history(
    conn: &Connection,
    owner_id: &str,
) -> Result<Vec<PlaybackHistoryEntry>, RepoError> {
    let mut stmt = conn
        .prepare(
            "SELECT entry_id, track_id, started_at_ms, updated_at_ms, position_ms,
                    duration_ms, completed, completed_at_ms, play_count, custom_track_version
             FROM playback_history
             WHERE owner_id = ?1
             ORDER BY updated_at_ms DESC, started_at_ms DESC, track_id ASC",
        )
        .map_err(|_| RepoError::ReadFailed)?;
    let rows = stmt
        .query_map([owner_id], |row| {
            Ok(PlaybackHistoryEntry {
                id: row.get(0)?,
                track_id: row.get(1)?,
                started_at_ms: row.get(2)?,
                updated_at_ms: row.get(3)?,
                position_ms: row.get(4)?,
                duration_ms: row.get(5)?,
                completed: row.get::<_, i64>(6)? != 0,
                completed_at_ms: row.get(7)?,
                play_count: row.get(8)?,
                custom_track_version: row.get(9)?,
            })
        })
        .map_err(|_| RepoError::ReadFailed)?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| RepoError::ReadFailed)
}

fn load_all_custom_tracks(
    conn: &Connection,
    owner_id: &str,
    fallback_display_name: &str,
) -> Result<Vec<PublishedCustomTrackAsset>, RepoError> {
    let mut stmt = conn
        .prepare(
            "SELECT track_id, version, recipe_json, creator_json, source_credits_json, created_at_ms
             FROM custom_tracks
             WHERE owner_id = ?1
             ORDER BY created_at_ms ASC, track_id ASC",
        )
        .map_err(|_| RepoError::ReadFailed)?;
    let rows = stmt
        .query_map([owner_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(|_| RepoError::ReadFailed)?;

    let mut result = Vec::new();
    for row in rows {
        let (track_id, version, recipe_json, creator_json, credits_json, created_at_ms) =
            row.map_err(|_| RepoError::ReadFailed)?;
        let recipe: Vec<SegmentRecipe> =
            serde_json::from_str(&recipe_json).map_err(|_| RepoError::ReadFailed)?;
        let creator: LibraryUserProfile = match creator_json.as_deref() {
            Some(json) => serde_json::from_str(json).map_err(|_| RepoError::ReadFailed)?,
            None => LibraryUserProfile {
                id: owner_id.to_owned(),
                display_name: fallback_display_name.to_owned(),
            },
        };
        let source_credits: Vec<CustomTrackSourceCredit> =
            serde_json::from_str(&credits_json).map_err(|_| RepoError::ReadFailed)?;
        result.push(PublishedCustomTrackAsset {
            track_id,
            version,
            recipe,
            creator,
            source_credits,
            created_at_ms,
        });
    }
    Ok(result)
}

fn map_graph_error(error: CustomGraphError) -> RepoError {
    match error {
        CustomGraphError::MissingSource => RepoError::MissingTrackReference,
        CustomGraphError::CircularReference => RepoError::CircularCustomTrack,
    }
}
