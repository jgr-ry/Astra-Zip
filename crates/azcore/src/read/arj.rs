//! Pending: replaced by the real reader.

use std::{path::Path, sync::Arc};

use super::Reader;
use crate::{
    error::{Error, Result},
    source::Source,
};

pub(crate) fn open(_src: Arc<Source>, _path: &Path) -> Result<Box<dyn Reader>> {
    Err(Error::Unsupported("arj: not yet".into()))
}
