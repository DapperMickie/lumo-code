//! Pasted and attached images. The bytes are kept content-addressed under `$LUMO_HOME/images`;
//! the trace records only the hash, so a session stays small and replays (resume, fork) reload
//! the exact bytes that were sent.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use lumo_llm::Image;
use serde::{Deserialize, Serialize};

pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRef {
    pub sha256: String,
    pub media_type: String,
    pub bytes: u64,
}

impl ImageRef {
    /// Short human description, e.g. `png · 182 KB`.
    pub fn describe(&self) -> String {
        let kind = self
            .media_type
            .strip_prefix("image/")
            .unwrap_or(&self.media_type);
        let size = match self.bytes {
            b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
            b if b >= 1024 => format!("{} KB", b / 1024),
            b => format!("{b} B"),
        };
        format!("{kind} · {size}")
    }
}

/// The image type from its magic bytes, if it's one models accept.
pub fn media_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

/// Whether a path looks like an image file by extension.
pub fn is_image_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp"
        )
    })
}

fn dir() -> PathBuf {
    crate::lumo_home().join("images")
}

fn blob_path(sha256: &str) -> PathBuf {
    dir().join(sha256)
}

pub fn store(bytes: &[u8]) -> Result<ImageRef> {
    let Some(media_type) = media_type(bytes) else {
        bail!("not a PNG, JPEG, GIF or WebP image");
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        bail!(
            "image is {} MB; the limit is {} MB",
            bytes.len() / (1024 * 1024),
            MAX_IMAGE_BYTES / (1024 * 1024)
        );
    }
    let sha256 = lumo_tools::sha256_hex(bytes);
    let path = blob_path(&sha256);
    if !path.exists() {
        std::fs::create_dir_all(dir())?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
    }
    Ok(ImageRef {
        sha256,
        media_type: media_type.into(),
        bytes: bytes.len() as u64,
    })
}

pub fn store_file(path: &Path) -> Result<ImageRef> {
    let meta = std::fs::metadata(path).with_context(|| path.display().to_string())?;
    if meta.len() as usize > MAX_IMAGE_BYTES {
        bail!(
            "{} is larger than {} MB",
            path.display(),
            MAX_IMAGE_BYTES / (1024 * 1024)
        );
    }
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    store(&bytes).with_context(|| path.display().to_string())
}

/// The image for the model, if its bytes are still stored and still match the hash.
pub fn load(r: &ImageRef) -> Option<Image> {
    let bytes = std::fs::read(blob_path(&r.sha256)).ok()?;
    (lumo_tools::sha256_hex(&bytes) == r.sha256).then(|| Image {
        media_type: r.media_type.clone(),
        data: BASE64.encode(&bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_load_round_trip() {
        let _home = lumo_tools::testing::test_home();

        let png = b"\x89PNG\r\n\x1a\nnot really";
        let r = store(png).unwrap();
        assert_eq!(r.media_type, "image/png");
        assert_eq!(r.bytes, png.len() as u64);
        assert_eq!(store(png).unwrap(), r);
        let img = load(&r).unwrap();
        assert_eq!(BASE64.decode(img.data).unwrap(), png);

        std::fs::write(blob_path(&r.sha256), b"tampered").unwrap();
        assert!(load(&r).is_none());
        assert!(store(b"plain text").is_err());
    }
}
