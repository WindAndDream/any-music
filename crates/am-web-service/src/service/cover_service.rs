use std::sync::Arc;

use crate::{
    auth::Actor,
    domain::cover::{
        CoverMetadata, CoverValidationError, MAX_COVER_TOTAL_BYTES_PER_OWNER, MAX_COVERS_PER_OWNER,
        RetainCoversInput, StoredCover, ValidatedCoverRetain, ValidatedCoverUpload,
        validate_cover_id,
    },
    error::ServiceError,
    repository::{CoverRepository, RepoError},
};

pub(crate) struct CoverService<R: CoverRepository> {
    repository: Arc<R>,
}

impl<R: CoverRepository> CoverService<R> {
    pub(crate) fn new(repository: Arc<R>) -> Self {
        Self { repository }
    }

    pub(crate) async fn upload(
        &self,
        actor: &Actor,
        declared_content_type: Option<&str>,
        data: Vec<u8>,
    ) -> Result<CoverMetadata, ServiceError> {
        if !actor.can_write_playlists() {
            return Err(ServiceError::Forbidden);
        }
        let validated = ValidatedCoverUpload::try_from_bytes(declared_content_type, data)
            .map_err(map_validation_error)?;
        self.repository
            .put_cover(
                actor.local_user_id.clone(),
                validated,
                MAX_COVERS_PER_OWNER,
                MAX_COVER_TOTAL_BYTES_PER_OWNER,
            )
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn get(
        &self,
        actor: &Actor,
        cover_id: &str,
    ) -> Result<StoredCover, ServiceError> {
        if !actor.can_read_playlists() {
            return Err(ServiceError::Forbidden);
        }
        validate_cover_id(cover_id).map_err(map_validation_error)?;
        self.repository
            .get_cover(actor.local_user_id.clone(), cover_id.to_owned())
            .await
            .map_err(map_read_error)
    }

    pub(crate) async fn delete(&self, actor: &Actor, cover_id: &str) -> Result<(), ServiceError> {
        if !actor.can_write_playlists() {
            return Err(ServiceError::Forbidden);
        }
        validate_cover_id(cover_id).map_err(map_validation_error)?;
        self.repository
            .delete_cover(actor.local_user_id.clone(), cover_id.to_owned())
            .await
            .map_err(map_write_error)
    }

    pub(crate) async fn retain(
        &self,
        actor: &Actor,
        input: RetainCoversInput,
    ) -> Result<usize, ServiceError> {
        if !actor.can_write_playlists() {
            return Err(ServiceError::Forbidden);
        }
        let validated =
            ValidatedCoverRetain::try_from_input(input).map_err(map_validation_error)?;
        self.repository
            .retain_covers(actor.local_user_id.clone(), validated)
            .await
            .map_err(map_write_error)
    }
}

fn map_validation_error(error: CoverValidationError) -> ServiceError {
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
        RepoError::LimitExceeded => ServiceError::Limit,
        RepoError::UserRetired => ServiceError::Forbidden,
        RepoError::Busy => ServiceError::Busy,
        RepoError::ReadFailed => ServiceError::ReadFailed,
        _ => ServiceError::WriteFailed,
    }
}
