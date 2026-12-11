//! `POST /import/resolve` (`docs/api-contract.md`): the server reads a link to a YouTube,
//! YouTube Music or Spotify playlist, album or track. It blocks: call it on a worker.

use serde_json::json;

use super::model::ImportedList;
use crate::api::{Api, ApiError};

impl Api {
    /// What the link holds. Fails with the server's own Vietnamese reason for a link it cannot
    /// read (`400`, `422`).
    pub fn import_resolve(&self, url: &str) -> Result<ImportedList, ApiError> {
        self.post::<_, ImportedList>("/import/resolve", &json!({ "url": url }), None)
            .map(|(list, _)| list)
    }
}
