pub(crate) mod preflight;
pub(crate) mod sqlite;

use std::future::Future;

use crate::domain::playlist::{PlaylistSummary, ValidatedNewPlaylist};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepoError {
    DuplicatePlaylistName,
    PlaylistLimitExceeded,
    UserRetired,
    Busy,
    ReadFailed,
    WriteFailed,
}

pub(crate) trait PlaylistRepository: Send + Sync {
    fn list_playlists(
        &self,
        owner_id: String,
    ) -> impl Future<Output = Result<Vec<PlaylistSummary>, RepoError>> + Send;

    fn create_playlist(
        &self,
        owner_id: String,
        new_playlist: ValidatedNewPlaylist,
        max_playlists: i64,
    ) -> impl Future<Output = Result<PlaylistSummary, RepoError>> + Send;
}
