use std::sync::Arc;

use crate::{
    auth::Actor,
    domain::{
        library::{
            ImportValidationError, LibraryImportCounts, LibraryImportInput, LibrarySettings,
            LibrarySnapshot, MAX_NAMESPACE_KEYS_PER_OWNER, NamespaceEntry, NamespaceListResult,
            PlaybackHistoryEntry, PutNamespaceInput, UpdateSettingsInput, UpsertHistoryInput,
            ValidatedHistoryUpsert, ValidatedLibraryImport, ValidatedNamespacePut,
            ValidatedSettingsPatch, validate_namespace_key, validate_namespace_name,
        },
        playlist::MAX_PLAYLISTS_PER_OWNER,
        track::{
            LibraryTrackRecord, LibraryUserProfile, MAX_TRACKS_PER_OWNER,
            PublishedCustomTrackAsset, UpsertTrackInput, ValidatedTrackUpsert, validate_track_id,
        },
    },
    error::ServiceError,
    repository::{LibraryRepository, NamespaceRepository, RepoError},
};

pub(crate) struct LibraryService<R: LibraryRepository + NamespaceRepository> {
    repository: Arc<R>,
}

impl<R: LibraryRepository + NamespaceRepository> LibraryService<R> {
    pub(crate) fn new(repository: Arc<R>) -> Self {
        Self { repository }
    }

    pub(crate) async fn get_revision(&self, actor: &Actor) -> Result<i64, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        self.repository
            .get_library_revision(actor.local_user_id.clone())
            .await
            .map_err(map_read_error)
    }

    pub(crate) async fn get_snapshot(
        &self,
        actor: &Actor,
    ) -> Result<LibrarySnapshot, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        self.repository
            .get_library_snapshot(actor.local_user_id.clone())
            .await
            .map_err(map_read_error)
    }

    pub(crate) async fn upsert_track(
        &self,
        actor: &Actor,
        track_id: &str,
        input: UpsertTrackInput,
    ) -> Result<(LibraryTrackRecord, Option<PublishedCustomTrackAsset>, i64), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        let validated =
            ValidatedTrackUpsert::try_from_input(track_id, input).map_err(ServiceError::Invalid)?;
        self.repository
            .upsert_track(actor.local_user_id.clone(), validated, MAX_TRACKS_PER_OWNER)
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn delete_track(
        &self,
        actor: &Actor,
        track_id: &str,
    ) -> Result<i64, ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_track_id(track_id).map_err(ServiceError::Invalid)?;
        self.repository
            .delete_track(actor.local_user_id.clone(), track_id.to_owned())
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn import_library(
        &self,
        actor: &Actor,
        input: LibraryImportInput,
    ) -> Result<(LibraryImportCounts, i64), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        let validated =
            ValidatedLibraryImport::try_from_input(input).map_err(|error| match error {
                ImportValidationError::Invalid(message) => ServiceError::Invalid(message),
                ImportValidationError::Limit => ServiceError::Limit,
            })?;
        self.repository
            .import_library(
                actor.local_user_id.clone(),
                validated,
                MAX_TRACKS_PER_OWNER,
                MAX_PLAYLISTS_PER_OWNER,
            )
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn upsert_history(
        &self,
        actor: &Actor,
        track_id: &str,
        input: UpsertHistoryInput,
    ) -> Result<(PlaybackHistoryEntry, i64), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        let validated = ValidatedHistoryUpsert::try_from_input(track_id, input)
            .map_err(ServiceError::Invalid)?;
        self.repository
            .upsert_history(actor.local_user_id.clone(), validated)
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn clear_history(&self, actor: &Actor) -> Result<(usize, i64), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        self.repository
            .clear_history(actor.local_user_id.clone())
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn update_settings(
        &self,
        actor: &Actor,
        input: UpdateSettingsInput,
    ) -> Result<(LibraryUserProfile, LibrarySettings, i64), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        let validated =
            ValidatedSettingsPatch::try_from_input(input).map_err(ServiceError::Invalid)?;
        self.repository
            .update_settings(actor.local_user_id.clone(), validated)
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn list_namespace(
        &self,
        actor: &Actor,
        namespace: &str,
    ) -> Result<NamespaceListResult, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_namespace_name(namespace).map_err(ServiceError::Invalid)?;
        self.repository
            .list_namespace(actor.local_user_id.clone(), namespace.to_owned())
            .await
            .map_err(map_read_error)
    }

    pub(crate) async fn get_namespace_entry(
        &self,
        actor: &Actor,
        namespace: &str,
        key: &str,
    ) -> Result<NamespaceEntry, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_namespace_name(namespace).map_err(ServiceError::Invalid)?;
        validate_namespace_key(key).map_err(ServiceError::Invalid)?;
        self.repository
            .get_namespace_entry(
                actor.local_user_id.clone(),
                namespace.to_owned(),
                key.to_owned(),
            )
            .await
            .map_err(map_read_error)
    }

    pub(crate) async fn put_namespace_entry(
        &self,
        actor: &Actor,
        namespace: &str,
        key: &str,
        input: PutNamespaceInput,
    ) -> Result<NamespaceEntry, ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        let validated = ValidatedNamespacePut::try_from_input(namespace, key, input)
            .map_err(ServiceError::Invalid)?;
        self.repository
            .put_namespace_entry(
                actor.local_user_id.clone(),
                validated,
                MAX_NAMESPACE_KEYS_PER_OWNER,
            )
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn delete_namespace_entry(
        &self,
        actor: &Actor,
        namespace: &str,
        key: &str,
        expected_revision: Option<i64>,
    ) -> Result<(), ServiceError> {
        if !actor.can_write_library() {
            return Err(ServiceError::Forbidden);
        }
        validate_namespace_name(namespace).map_err(ServiceError::Invalid)?;
        validate_namespace_key(key).map_err(ServiceError::Invalid)?;
        self.repository
            .delete_namespace_entry(
                actor.local_user_id.clone(),
                namespace.to_owned(),
                key.to_owned(),
                expected_revision,
            )
            .await
            .map_err(map_write_error)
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
        RepoError::CircularCustomTrack => ServiceError::Invalid("自定义歌曲存在循环引用。"),
        RepoError::TrackReferencedByCustomTrack => {
            ServiceError::Conflict("该曲目仍被自定义歌曲引用，不能删除。")
        }
        RepoError::InvalidCustomTrackBinding => {
            ServiceError::Invalid("自定义歌曲配方未绑定有效的自定义曲目。")
        }
        RepoError::UserRetired => ServiceError::Forbidden,
        RepoError::Busy => ServiceError::Busy,
        RepoError::ReadFailed => ServiceError::ReadFailed,
        RepoError::WriteFailed
        | RepoError::DuplicateAccountName
        | RepoError::DuplicateAccountIdentity => ServiceError::WriteFailed,
    }
}
