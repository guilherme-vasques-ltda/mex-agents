use crate::LockExt as _;
use sha2::{Digest as _, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

struct Upload {
    end: u64,
    digest: Sha256,
    seen: Instant,
}

pub(crate) fn received_digest(path: &Path, offset: u64, bytes: &[u8], completed_size: Option<u64>) -> Option<[u8; 32]> {
    static UPLOADS: OnceLock<Mutex<HashMap<PathBuf, Upload>>> = OnceLock::new();
    let end = offset.checked_add(bytes.len() as u64)?;
    let format = super::format(path.file_name()?.to_str()?);
    if end > super::MAX_INPUT
        || completed_size.is_some_and(|size| size > super::MAX_INPUT)
        || (super::media::image_format(&format).is_none() && !matches!(format.as_str(), "pdf" | "mp4" | "mov" | "m4v"))
    {
        return None;
    }
    let path = std::path::absolute(path).ok()?;
    let mut uploads = UPLOADS.get_or_init(Mutex::default).locked();
    let now = Instant::now();
    uploads.retain(|_, state| now.duration_since(state.seen) < Duration::from_secs(15 * 60));
    if offset == 0 && uploads.len() < 512 {
        uploads.entry(path.clone()).or_insert_with(|| Upload { end: 0, digest: Sha256::new(), seen: now });
    }
    let state = uploads.get_mut(&path)?;
    if offset == state.end {
        state.digest.update(bytes);
        state.end = end;
    } else if end > state.end {
        return None;
    }
    state.seen = now;
    (completed_size == Some(state.end)).then(|| state.digest.clone().finalize().into())
}
