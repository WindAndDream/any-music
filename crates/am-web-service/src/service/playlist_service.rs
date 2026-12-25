use std::sync::Arc;

use serde::Serialize;

use crate::{
    auth::{Actor, Permission},
    domain::playlist::{
        CreatePlaylistInput, MAX_PLAYLISTS_PER_OWNER, PlaylistSummary, ValidatedNewPlaylist,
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
        if !actor.allows(Permission::Read) {
            return Err(ServiceError::Forbidden);
        }
        let playlists = self
            .repository
            .list_playlists(actor.local_user_id.clone())
            .await
            .map_err(map_read_error)?;
        Ok(PlaylistListResult {
            playlists,
            can_create: actor.allows(Permission::Create),
        })
    }

    pub(crate) async fn create(
        &self,
        actor: &Actor,
        input: CreatePlaylistInput,
    ) -> Result<PlaylistSummary, ServiceError> {
        if !actor.allows(Permission::Create) {
            return Err(ServiceError::Forbidden);
        }
        let validated = ValidatedNewPlaylist::try_from_input(input)
            .map_err(|error| ServiceError::Invalid(error.message()))?;
        self.repository
            .create_playlist(
                actor.local_user_id.clone(),
                validated,
                MAX_PLAYLISTS_PER_OWNER,
            )
            .await
            .map_err(map_write_error)
    }
}

fn map_read_error(error: RepoError) -> ServiceError {
    match error {
        RepoError::Busy => ServiceError::Busy,
        _ => ServiceError::ReadFailed,
    }
}

fn map_write_error(error: RepoError) -> ServiceError {
    match error {
        RepoError::DuplicatePlaylistName => ServiceError::Invalid("已存在同名歌单，请换一个名称。"),
        RepoError::PlaylistLimitExceeded => ServiceError::Limit,
        RepoError::UserRetired => ServiceError::Forbidden,
        RepoError::Busy => ServiceError::Busy,
        RepoError::ReadFailed => ServiceError::ReadFailed,
        RepoError::WriteFailed => ServiceError::WriteFailed,
    }
}
