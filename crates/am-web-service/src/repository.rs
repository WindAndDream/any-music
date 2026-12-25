pub(crate) mod preflight;
pub(crate) mod sqlite;

use std::future::Future;

use crate::domain::{
    account::{AccountStatusUpdate, SourceAccount, ValidatedAccountPatch, ValidatedNewAccount},
    cover::{CoverMetadata, StoredCover, ValidatedCoverRetain, ValidatedCoverUpload},
    library::{
        LibraryImportCounts, LibrarySettings, LibrarySnapshot, NamespaceEntry, NamespaceListResult,
        PlaybackHistoryEntry, ValidatedHistoryUpsert, ValidatedLibraryImport,
        ValidatedNamespacePut, ValidatedSettingsPatch,
    },
    playlist::{
        PlaylistDetail, PlaylistSummary, ValidatedNewPlaylist, ValidatedPlaylistOrder,
        ValidatedPlaylistPatch, ValidatedPlaylistTracks,
    },
    track::{
        LibraryTrackRecord, LibraryUserProfile, PublishedCustomTrackAsset, ValidatedTrackUpsert,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepoError {
    NotFound,
    RevisionConflict,
    DuplicatePlaylistName,
    DuplicateAccountName,
    DuplicateAccountIdentity,
    LimitExceeded,
    MissingTrackReference,
    CircularCustomTrack,
    TrackReferencedByCustomTrack,
    InvalidCustomTrackBinding,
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

    fn get_playlist(
        &self,
        owner_id: String,
        playlist_id: String,
    ) -> impl Future<Output = Result<PlaylistDetail, RepoError>> + Send;

    fn create_playlist(
        &self,
        owner_id: String,
        new_playlist: ValidatedNewPlaylist,
        max_playlists: i64,
    ) -> impl Future<Output = Result<PlaylistSummary, RepoError>> + Send;

    fn update_playlist(
        &self,
        owner_id: String,
        playlist_id: String,
        patch: ValidatedPlaylistPatch,
    ) -> impl Future<Output = Result<(PlaylistDetail, i64), RepoError>> + Send;

    fn delete_playlist(
        &self,
        owner_id: String,
        playlist_id: String,
        expected_revision: Option<i64>,
    ) -> impl Future<Output = Result<i64, RepoError>> + Send;

    fn reorder_playlists(
        &self,
        owner_id: String,
        order: ValidatedPlaylistOrder,
    ) -> impl Future<Output = Result<(Vec<String>, i64), RepoError>> + Send;

    fn replace_playlist_tracks(
        &self,
        owner_id: String,
        playlist_id: String,
        update: ValidatedPlaylistTracks,
    ) -> impl Future<Output = Result<(PlaylistDetail, i64), RepoError>> + Send;
}

pub(crate) trait LibraryRepository: Send + Sync {
    fn get_library_revision(
        &self,
        owner_id: String,
    ) -> impl Future<Output = Result<i64, RepoError>> + Send;

    fn get_library_snapshot(
        &self,
        owner_id: String,
    ) -> impl Future<Output = Result<LibrarySnapshot, RepoError>> + Send;

    fn upsert_track(
        &self,
        owner_id: String,
        upsert: ValidatedTrackUpsert,
        max_tracks: i64,
    ) -> impl Future<
        Output = Result<(LibraryTrackRecord, Option<PublishedCustomTrackAsset>, i64), RepoError>,
    > + Send;

    fn delete_track(
        &self,
        owner_id: String,
        track_id: String,
    ) -> impl Future<Output = Result<i64, RepoError>> + Send;

    fn import_library(
        &self,
        owner_id: String,
        import: ValidatedLibraryImport,
        max_tracks: i64,
        max_playlists: i64,
    ) -> impl Future<Output = Result<(LibraryImportCounts, i64), RepoError>> + Send;

    fn upsert_history(
        &self,
        owner_id: String,
        entry: ValidatedHistoryUpsert,
    ) -> impl Future<Output = Result<(PlaybackHistoryEntry, i64), RepoError>> + Send;

    fn clear_history(
        &self,
        owner_id: String,
    ) -> impl Future<Output = Result<(usize, i64), RepoError>> + Send;

    fn update_settings(
        &self,
        owner_id: String,
        patch: ValidatedSettingsPatch,
    ) -> impl Future<Output = Result<(LibraryUserProfile, LibrarySettings, i64), RepoError>> + Send;
}

pub(crate) trait NamespaceRepository: Send + Sync {
    fn list_namespace(
        &self,
        owner_id: String,
        namespace: String,
    ) -> impl Future<Output = Result<NamespaceListResult, RepoError>> + Send;

    fn get_namespace_entry(
        &self,
        owner_id: String,
        namespace: String,
        key: String,
    ) -> impl Future<Output = Result<NamespaceEntry, RepoError>> + Send;

    fn put_namespace_entry(
        &self,
        owner_id: String,
        put: ValidatedNamespacePut,
        max_keys: i64,
    ) -> impl Future<Output = Result<NamespaceEntry, RepoError>> + Send;

    fn delete_namespace_entry(
        &self,
        owner_id: String,
        namespace: String,
        key: String,
        expected_revision: Option<i64>,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;
}

pub(crate) trait CoverRepository: Send + Sync {
    fn put_cover(
        &self,
        owner_id: String,
        upload: ValidatedCoverUpload,
        max_covers: i64,
        max_total_bytes: i64,
    ) -> impl Future<Output = Result<CoverMetadata, RepoError>> + Send;

    fn get_cover(
        &self,
        owner_id: String,
        cover_id: String,
    ) -> impl Future<Output = Result<StoredCover, RepoError>> + Send;

    fn delete_cover(
        &self,
        owner_id: String,
        cover_id: String,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    fn retain_covers(
        &self,
        owner_id: String,
        retain: ValidatedCoverRetain,
    ) -> impl Future<Output = Result<usize, RepoError>> + Send;
}

pub(crate) trait AccountRepository: Send + Sync {
    fn list_accounts(
        &self,
        owner_id: String,
    ) -> impl Future<Output = Result<Vec<SourceAccount>, RepoError>> + Send;

    fn get_account(
        &self,
        owner_id: String,
        account_id: String,
    ) -> impl Future<Output = Result<SourceAccount, RepoError>> + Send;

    fn create_account(
        &self,
        owner_id: String,
        account: ValidatedNewAccount,
        max_accounts: i64,
    ) -> impl Future<Output = Result<SourceAccount, RepoError>> + Send;

    fn update_account(
        &self,
        owner_id: String,
        account_id: String,
        patch: ValidatedAccountPatch,
    ) -> impl Future<Output = Result<SourceAccount, RepoError>> + Send;

    fn delete_account(
        &self,
        owner_id: String,
        account_id: String,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    fn load_account_credentials(
        &self,
        owner_id: String,
        account_id: String,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, RepoError>> + Send;

    fn save_account_credentials(
        &self,
        owner_id: String,
        account_id: String,
        ciphertext: Vec<u8>,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    fn commit_account_login(
        &self,
        owner_id: String,
        account_id: String,
        platform_user_id: String,
        platform_nickname: Option<String>,
        ciphertext: Vec<u8>,
    ) -> impl Future<Output = Result<SourceAccount, RepoError>> + Send;

    fn update_account_status(
        &self,
        owner_id: String,
        account_id: String,
        update: AccountStatusUpdate,
    ) -> impl Future<Output = Result<SourceAccount, RepoError>> + Send;
}
