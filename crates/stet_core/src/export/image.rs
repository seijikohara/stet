//! Images inside an HTML document.

use std::{fs, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::url::{self, decode};

/// The extensions of the images that browsers show, and their types.
const TYPES: [(&str, &str); 9] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("svg", "image/svg+xml"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
];

/// Returns a URL that contains the image, or `None` when the target is not an image
/// that Stet can read.
pub(super) fn data_url(folder: &Path, target: &str) -> Option<String> {
    if url::is_external(target) {
        return None;
    }
    let path = decode(url::parts(target).path);
    let path = folder.join(path);
    let extension = path.extension()?.to_ascii_lowercase();
    let (_, media_type) = TYPES.iter().find(|(known, _)| extension == *known)?;
    let bytes = fs::read(&path).ok()?;
    Some(format!(
        "data:{media_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}
