use std::sync::Arc;

use serde::Serialize;

use crate::{
    auth::Actor,
    domain::playlist::{
        CreatePlaylistInput, MAX_PLAYLISTS_PER_OWNER, PlaylistDetail, PlaylistSummary,
        PlaylistValidationError, ReorderPlaylistsInput, UpdatePlaylistInput,
        UpdatePlaylistTracksInput, ValidatedNewPlaylist, ValidatedPlaylistOrder,
        ValidatedPlaylistPatch, ValidatedPlaylistTracks, validate_playlist_id,
    },
    error::ServiceError,
    repository::{PlaylistRepository, RepoError},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaylistListResult {
    pub(crate) playlists: Vec<PlaylistSummary>,
    pub(crate) can_create: bool,
}

pub(crate) struct PlaylistService<R: PlaylistRepository> {
    repository: Arc<R>,
}

impl<R: PlaylistRepository> PlaylistService<R> {
    pub(crate) fn new(repository: Arc<R>) -> Self {
        Self { repository }
    }

    pub(crate) async fn list(&self, actor: &Actor) -> Result<PlaylistListResult, ServiceError> {
        if !actor.can_read_playlists() {
            return Err(ServiceError::Forbidden);
        }
        let playlists = self
            .repository
            .list_playlists(actor.local_user_id.clone())
            .await
            .map_err(map_read_error)?;
        Ok(PlaylistListResult {
            playlists,
            can_create: actor.can_create_playlists(),
        })
    }

    pub(crate) async fn get(
        &self,
        actor: &Actor,
        playlist_id: &str,
    ) -> Result<PlaylistDetail, ServiceError> {
        if !actor.can_read_playlists() {
            return Err(ServiceError::Forbidden);
        }
        validate_playlist_id(playlist_id).map_err(map_validation_error)?;
        self.repository
            .get_playlist(actor.local_user_id.clone(), playlist_id.to_owned())
            .await
            .map_err(map_read_error)
    }

    pub(crate) async fn create(
        &self,
        actor: &Actor,
        input: CreatePlaylistInput,
    ) -> Result<PlaylistSummary, ServiceError> {
        if !actor.can_create_playlists() {
            return Err(ServiceError::Forbidden);
        }
        let validated =
            ValidatedNewPlaylist::try_from_input(input).map_err(map_validation_error)?;
        self.repository
            .create_playlist(
                actor.local_user_id.clone(),
                validated,
                MAX_PLAYLISTS_PER_OWNER,
            )
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn update(
        &self,
        actor: &Actor,
        playlist_id: &str,
        input: UpdatePlaylistInput,
    ) -> Result<(PlaylistDetail, i64), ServiceError> {
        if !actor.can_write_playlists() {
            return Err(ServiceError::Forbidden);
        }
        validate_playlist_id(playlist_id).map_err(map_validation_error)?;
        let validated =
            ValidatedPlaylistPatch::try_from_input(input).map_err(map_validation_error)?;
        self.repository
            .update_playlist(
                actor.local_user_id.clone(),
                playlist_id.to_owned(),
                validated,
            )
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn delete(
        &self,
        actor: &Actor,
        playlist_id: &str,
        expected_revision: Option<i64>,
    ) -> Result<i64, ServiceError> {
        if !actor.can_write_playlists() {
            return Err(ServiceError::Forbidden);
        }
        validate_playlist_id(playlist_id).map_err(map_validation_error)?;
        self.repository
            .delete_playlist(
                actor.local_user_id.clone(),
                playlist_id.to_owned(),
                expected_revision,
            )
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn reorder(
        &self,
        actor: &Actor,
        input: ReorderPlaylistsInput,
    ) -> Result<(Vec<String>, i64), ServiceError> {
        if !actor.can_write_playlists() {
            return Err(ServiceError::Forbidden);
        }
        let validated =
            ValidatedPlaylistOrder::try_from_input(input).map_err(map_validation_error)?;
        self.repository
            .reorder_playlists(actor.local_user_id.clone(), validated)
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn replace_tracks(
        &self,
        actor: &Actor,
        playlist_id: &str,
        input: UpdatePlaylistTracksInput,
    ) -> Result<(PlaylistDetail, i64), ServiceError> {
        if !actor.can_write_playlists() {
            return Err(ServiceError::Forbidden);
        }
        validate_playlist_id(playlist_id).map_err(map_validation_error)?;
        let validated =
            ValidatedPlaylistTracks::try_from_input(input).map_err(map_validation_error)?;
        self.repository
            .replace_playlist_tracks(
                actor.local_user_id.clone(),
                playlist_id.to_owned(),
                validated,
            )
            .await
            .map_err(map_write_error)
    }
}

fn map_validation_error(error: PlaylistValidationError) -> ServiceError {
    if error.is_limit() {
        ServiceError::Limit
    } else {
        ServiceError::Invalid(error.message())
    }
}

fn map_read_error(error: RepoError) -> ServiceError {
    match error {
        RepoError::NotFound => ServiceError::NotFound,
        RepoError::UserRetired => ServiceError::Forbidden,
        RepoError::Busy => ServiceError::Busy,
        _ => ServiceError::ReadFailed,
    }
}

fn map_write_error(error: RepoError) -> ServiceError {
    match error {
        RepoError::NotFound => ServiceError::NotFound,
        RepoError::RevisionConflict => {
            ServiceError::Conflict("数据已被其他操作修改，请刷新后重试。")
        }
        RepoError::DuplicatePlaylistName => ServiceError::Invalid("已存在同名歌单，请换一个名称。"),
        RepoError::LimitExceeded => ServiceError::Limit,
        RepoError::MissingTrackReference => ServiceError::Invalid("包含不存在的曲目标识。"),
        RepoError::UserRetired => ServiceError::Forbidden,
        RepoError::Busy => ServiceError::Busy,
        RepoError::ReadFailed => ServiceError::ReadFailed,
        _ => ServiceError::WriteFailed,
    }
}
