//! The images of a paragraph.

use std::{
    io,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{
    Bounds, DevicePixels, ImageCacheError, ImgResourceLoader, Pixels, RenderImage, Resource,
    SMOOTH_SVG_SCALE_FACTOR, Size, point, px,
};
use stet_core::markdown::{Link, Span, Style as Format};

use super::{Builder, Shape, pieces::Base};

/// The space between an image and the text around it, in relation to the text.
const SPACE: f32 = 0.5;

/// The pixels of an image.
#[derive(Clone, Debug)]
pub(crate) struct Picture {
    pub image: Arc<RenderImage>,
}

/// The state of an image in the document.
enum Loaded {
    Ready(Picture, Size<Pixels>),
    Waiting(Arc<Path>),
    /// The text for the reader.
    Failed(String),
}

impl Builder<'_> {
    /// Adds a line of a paragraph with its images, and returns the height. A line that
    /// contains only images becomes the caption of the images.
    pub(super) fn add_line_with_images(
        &mut self,
        index: usize,
        line: &Range<usize>,
        top: Pixels,
        base: &Base,
        line_height: Pixels,
    ) -> Pixels {
        let mut notes = Vec::new();
        let mut pictures = Vec::new();
        for (span, link) in images(&self.block.spans, line) {
            match self.load(link) {
                Loaded::Ready(picture, size) => pictures.push((picture, size)),
                Loaded::Waiting(path) => self.layout.waiting.push(path),
                Loaded::Failed(reason) => {
                    let space = if span.content.is_empty() { "" } else { " " };
                    notes.push((span.range.end, format!("{space}({reason})")));
                }
            }
        }
        if pictures.is_empty() {
            return self.add_line(index, line, top, base, line_height, &notes);
        }
        let space = self.em(SPACE);
        if self.has_only_images(line) {
            let mut y = top + space;
            for (picture, size) in pictures {
                y += self.add_picture(picture, size, y) + space;
            }
            let (base, height) = (self.small_base(), self.small_line_height());
            let caption = self.add_line(index, line, y, &base, height, &notes);
            return y + caption - top;
        }
        let mut y = top + self.add_line(index, line, top, base, line_height, &notes) + space;
        for (picture, size) in pictures {
            y += self.add_picture(picture, size, y) + space;
        }
        y - top
    }

    fn has_only_images(&self, line: &Range<usize>) -> bool {
        let presentation = self.block.present(line.clone(), false);
        presentation.runs.iter().all(|run| {
            let is_image = |index: usize| matches!(self.block.spans[index].style, Format::Image(_));
            run.style.link.is_some_and(is_image)
                || presentation.text[run.range.clone()].trim().is_empty()
        })
    }

    /// Adds an image that is not wider than the column. Returns its height.
    fn add_picture(&mut self, picture: Picture, natural: Size<Pixels>, top: Pixels) -> Pixels {
        let scale = (self.width() / natural.width).min(1.);
        let size = natural.map(|side| (side * scale).round().max(px(1.)));
        self.layout.shapes.push(Shape::Picture {
            bounds: Bounds::new(point(self.left, top), size),
            picture,
        });
        size.height
    }

    fn load(&mut self, link: &Link) -> Loaded {
        let path = match local_path(&link.target, self.setting.folder) {
            Ok(path) => path,
            Err(reason) => return Loaded::Failed(reason),
        };
        let resource = Resource::Path(Arc::clone(&path));
        match self.cx.fetch_asset::<ImgResourceLoader>(&resource) {
            None => Loaded::Waiting(path),
            Some(Ok(image)) => {
                // GPUI renders an SVG image with more pixels than its size.
                let is_vector = path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
                let scale = if is_vector {
                    SMOOTH_SVG_SCALE_FACTOR
                } else {
                    1.
                };
                let side = |DevicePixels(side): DevicePixels| px(side as f32 / scale);
                let size = image.size(0).map(side);
                if size.width <= px(0.) || size.height <= px(0.) {
                    return Loaded::Failed(format!("{} has no pixels", link.target));
                }
                Loaded::Ready(Picture { image }, size)
            }
            Some(Err(error)) => Loaded::Failed(reason(&link.target, &error)),
        }
    }
}

/// Returns the images that start in a line.
fn images<'a>(
    spans: &'a [Span],
    line: &'a Range<usize>,
) -> impl Iterator<Item = (&'a Span, &'a Link)> {
    spans.iter().filter_map(|span| match &span.style {
        Format::Image(link) if line.contains(&span.range.start) => Some((span, link)),
        _ => None,
    })
}

/// Returns why an image has no picture.
fn reason(target: &str, error: &ImageCacheError) -> String {
    match error {
        ImageCacheError::Io(error) if error.kind() == io::ErrorKind::NotFound => {
            format!("{target} does not exist")
        }
        ImageCacheError::Io(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            format!("Stet has no permission to read {target}")
        }
        ImageCacheError::Io(error) if error.kind() == io::ErrorKind::FileTooLarge => {
            format!("{target} is too large")
        }
        _ => format!("{target} is not an image that Stet can read"),
    }
}

/// Returns the file of an image, or the text that the reader sees instead of the image.
/// Stet does not load anything from the network.
pub(crate) fn local_path(target: &str, folder: Option<&Path>) -> Result<Arc<Path>, String> {
    let path = match target.split_once(':') {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("file") => {
            let path = rest.strip_prefix("//").unwrap_or(rest);
            decoded(path.strip_prefix("localhost").unwrap_or(path))
        }
        // One letter before a colon can be a part of a name, but a scheme is longer.
        Some((scheme, _))
            if scheme.len() > 1 && scheme.chars().all(|part| part.is_ascii_alphanumeric()) =>
        {
            return Err(target.to_owned());
        }
        _ if target.starts_with("//") => return Err(target.to_owned()),
        // A web page can add a query to the name of a file.
        _ => decoded(target.split(['?', '#']).next().unwrap_or(target)),
    };
    if path.is_absolute() {
        return Ok(path.into());
    }
    let folder = folder.ok_or_else(|| format!("save the document to show {target}"))?;
    Ok(folder.join(path).into())
}

/// Replaces the escapes of a URL, such as `%20`.
fn decoded(text: &str) -> PathBuf {
    let bytes = text.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut position = 0;
    while let Some(byte) = bytes.get(position) {
        let escape = (*byte == b'%')
            .then(|| text.get(position + 1..position + 3))
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        result.push(escape.unwrap_or(*byte));
        position += if escape.is_some() { 3 } else { 1 };
    }
    PathBuf::from(String::from_utf8_lossy(&result).into_owned())
}
