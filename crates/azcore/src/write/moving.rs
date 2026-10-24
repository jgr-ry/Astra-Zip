//! Compressing into a ZIP while deleting each original once it is safely in
//! the archive ("move to archive"): no room is needed for both. (Filled in below.)

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    journal::{Journal, Pending},
    progress::Progress,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateJob {
    pub options: super::CreateOptions,
}

pub(crate) fn describe(id: &str, created: i64, j: &CreateJob, _steps: &[serde_json::Value]) -> Pending {
    Pending {
        id: id.to_string(),
        created,
        kind: "create".into(),
        archive: j.options.output.clone(),
        target: j.options.sources.first().cloned().unwrap_or_default(),
        bytes_total: 0,
        bytes_done: 0,
        files_total: 0,
        files_done: 0,
        consuming: false,
        moving: true,
        needs_password: false,
    }
}

pub(crate) fn resume(_journal: Journal, _j: CreateJob, _steps: &[serde_json::Value], _password: Option<&str>, _progress: &Progress) -> Result<super::CreateReport> {
    Err(Error::Other("todo".into()))
}

pub(crate) fn settle(_journal: Journal, _j: CreateJob, _steps: &[serde_json::Value]) -> Result<()> {
    Err(Error::Other("todo".into()))
}
