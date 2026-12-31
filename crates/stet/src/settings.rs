//! The settings of the app.
//!
//! macOS keeps the settings in the user defaults. The app reads them at the
//! start, and writes them after every change.

use std::path::{Path, PathBuf};

use gpui_kit::{App, BorrowAppContext as _, Global};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use stet_core::{
    document::{Encoding, Fingerprint, Format, KnownEncoding, LineEnding},
    library::moved,
};

/// The key in the user defaults.
const KEY: &str = "settings";
/// The key for the last settings that this version of the app could not read completely.
const UNREADABLE_KEY: &str = "settings-unreadable";
/// The number of folders that the app remembers.
const FOLDER_LIMIT: usize = 20;
/// The number of files whose selected encoding the app remembers. Every change of the
/// settings writes all of them.
const ENCODING_LIMIT: usize = 500;
/// The text sizes of a document in pixels, from the smallest to the largest.
pub const TEXT_SIZES: [u8; 9] = [13, 14, 15, 16, 17, 18, 20, 22, 25];
const DEFAULT_TEXT_SIZE: u8 = 16;

/// The values that a user can change, and the state of the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Values {
    /// The size of the text of a document in pixels.
    pub text_size: u8,
    pub text_width: TextWidth,
    pub line_spacing: LineSpacing,
    pub saves_automatically: bool,

    /// Whether the window shows the marks of the review.
    pub shows_review: bool,
    #[serde(deserialize_with = "read_review")]
    pub review: stet_review::Settings,
    pub reviews_english: bool,
    pub reviews_japanese: bool,
    /// Whether the review asks macOS for the spelling of each word.
    pub checks_spelling: bool,

    /// Whether a new document uses the line breaks of Windows.
    pub uses_crlf: bool,
    pub reopens_folder: bool,

    /// The folders. The first one was open most recently.
    pub folders: Vec<PathBuf>,
    /// Whether the window showed a folder at the end.
    pub has_folder: bool,
    pub tabs: Vec<SavedTab>,
    pub active_tab: usize,
    /// The encodings that the user selected. The last one is the most recent.
    pub encodings: Vec<SelectedEncoding>,
    pub hides_sidebar: bool,
    pub hides_panel: bool,
}

/// The width of the text of a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextWidth {
    Narrow,
    #[default]
    Medium,
    Wide,
}

/// The distance between the lines of a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineSpacing {
    Compact,
    #[default]
    Regular,
    Loose,
}

/// A document that was open at the end of the last session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTab {
    /// The file. A document without a file has a draft in the support folder.
    pub path: PathBuf,
    /// Whether the file is a draft.
    pub is_draft: bool,
    /// The insertion point in bytes.
    pub position: usize,
    /// The encoding of the file that Stet last read or wrote. The document can have another
    /// one for its next save. See [`KnownEncoding`] for the effect after a change of the file.
    #[serde(flatten, with = "SavedKnownEncoding")]
    pub known: KnownEncoding,
}

/// The encoding that the user selected for a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectedEncoding {
    pub path: PathBuf,
    /// The encoding, and the file that Stet last read or wrote.
    #[serde(flatten, with = "SavedKnownEncoding")]
    pub known: KnownEncoding,
}

/// The fields of an encoding in the settings.
#[derive(Serialize, Deserialize)]
#[serde(remote = "KnownEncoding")]
struct SavedKnownEncoding {
    #[serde(with = "SavedEncoding", default)]
    encoding: Encoding,
    /// An older version of the app did not save the value. The encoding then works like the
    /// one of a changed file.
    #[serde(with = "SavedFingerprint", default, skip_serializing_if = "is_missing")]
    fingerprint: Fingerprint,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Fingerprint")]
struct SavedFingerprint(#[serde(getter = "fingerprint_text")] String);

impl From<SavedFingerprint> for Fingerprint {
    fn from(saved: SavedFingerprint) -> Self {
        saved.0.into()
    }
}

fn fingerprint_text(fingerprint: &Fingerprint) -> String {
    fingerprint.as_str().to_owned()
}

fn is_missing(fingerprint: &Fingerprint) -> bool {
    *fingerprint == Fingerprint::default()
}

/// The names of the encodings in the settings.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Encoding")]
enum SavedEncoding {
    Utf8,
    Utf8WithMark,
    Utf16Le,
    Utf16Be,
    ShiftJis,
    EucJp,
}

impl TextWidth {
    pub const ALL: [Self; 3] = [Self::Narrow, Self::Medium, Self::Wide];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Narrow => "Narrow",
            Self::Medium => "Medium",
            Self::Wide => "Wide",
        }
    }

    /// Returns the number of Latin characters in a line.
    pub const fn characters(self) -> usize {
        match self {
            Self::Narrow => 60,
            Self::Medium => 72,
            Self::Wide => 88,
        }
    }
}

impl LineSpacing {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Regular, Self::Loose];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Regular => "Regular",
            Self::Loose => "Loose",
        }
    }

    /// Returns the height of a line in relation to the size of the text.
    pub const fn factor(self) -> f32 {
        match self {
            Self::Compact => 1.5,
            Self::Regular => 1.65,
            Self::Loose => 1.85,
        }
    }
}

impl Default for Values {
    fn default() -> Self {
        Self {
            text_size: DEFAULT_TEXT_SIZE,
            text_width: TextWidth::default(),
            line_spacing: LineSpacing::default(),
            saves_automatically: true,
            shows_review: true,
            review: stet_review::Settings::default(),
            reviews_english: true,
            reviews_japanese: true,
            checks_spelling: false,
            uses_crlf: false,
            reopens_folder: true,
            folders: Vec::new(),
            has_folder: false,
            tabs: Vec::new(),
            active_tab: 0,
            encodings: Vec::new(),
            hides_sidebar: false,
            hides_panel: false,
        }
    }
}

impl Values {
    /// Reads every value on its own. A value that another version of the app
    /// wrote must not reset all other values.
    ///
    /// The second result tells whether the values contain everything from the text.
    fn read(text: &str) -> (Self, bool) {
        let mut values = Self::default();
        let saved: Map<String, Value> = match serde_json::from_str(text) {
            Ok(saved) => saved,
            Err(error) => {
                log::warn!("the settings are not valid: {error}");
                return (values, false);
            }
        };
        for (name, value) in saved.clone() {
            let Ok(Value::Object(mut fields)) = serde_json::to_value(&values) else {
                break;
            };
            fields.insert(name.clone(), value);
            match serde_json::from_value(Value::Object(fields)) {
                Ok(changed) => values = changed,
                Err(error) => log::warn!("the setting {name} is not valid: {error}"),
            }
        }
        let read = serde_json::to_value(&values).unwrap_or_default();
        let is_complete = saved
            .iter()
            .all(|(name, value)| read.get(name).is_none_or(|read| read == value));
        (values, is_complete)
    }

    /// Moves a folder to the start of the list, or adds it.
    pub fn remember(&mut self, folder: &Path) {
        self.folders.retain(|known| known != folder);
        self.folders.insert(0, folder.to_owned());
        self.folders.truncate(FOLDER_LIMIT);
        self.has_folder = true;
    }

    /// Returns the encoding that the user selected for a file.
    pub fn selected_encoding(&self, path: &Path) -> Option<&KnownEncoding> {
        let selected = self
            .encodings
            .iter()
            .find(|selected| selected.path == path)?;
        Some(&selected.known)
    }

    /// Remembers the encoding that the user selected for a file.
    pub fn select_encoding(&mut self, path: &Path, known: KnownEncoding) {
        self.encodings.retain(|known| known.path != path);
        self.encodings.push(SelectedEncoding {
            path: path.to_owned(),
            known,
        });
        let outdated = self.encodings.len().saturating_sub(ENCODING_LIMIT);
        self.encodings.drain(..outdated);
    }

    /// Follows a file or a folder to its new path. An older entry for the new path belongs to
    /// a file that is gone.
    pub fn move_encodings(&mut self, from: &Path, to: &Path) {
        self.encodings
            .retain(|known| known.path.starts_with(from) || !known.path.starts_with(to));
        for known in &mut self.encodings {
            known.path = moved(&known.path, from, to);
        }
    }

    /// Selects the next larger or smaller text.
    pub fn change_text_size(&mut self, is_larger: bool) {
        let larger = TEXT_SIZES.iter().find(|size| **size > self.text_size);
        let smaller = TEXT_SIZES.iter().rfind(|size| **size < self.text_size);
        if let Some(size) = if is_larger { larger } else { smaller } {
            self.text_size = *size;
        }
    }

    /// Selects the text size of a new installation.
    pub fn reset_text_size(&mut self) {
        self.text_size = DEFAULT_TEXT_SIZE;
    }

    /// Returns the size of the text. A damaged value must not make a document
    /// unreadable.
    pub fn text_size(&self) -> f32 {
        let limits = (TEXT_SIZES[0], TEXT_SIZES[TEXT_SIZES.len() - 1]);
        f32::from(self.text_size.clamp(limits.0, limits.1))
    }

    /// Returns the properties of a new document.
    pub fn new_format(&self) -> Format {
        Format {
            line_ending: if self.uses_crlf {
                LineEnding::CrLf
            } else {
                LineEnding::Lf
            },
            ..Format::default()
        }
    }
}

/// Reads every rule and every word on its own. A rule of another version of the app must
/// not remove the words of the user.
fn read_review<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<stet_review::Settings, D::Error> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Saved {
        disabled: Vec<Value>,
        glossary: Vec<Value>,
    }

    fn readable<T: DeserializeOwned>(values: Vec<Value>) -> impl Iterator<Item = T> {
        let read = |value| serde_json::from_value(value).ok();
        values.into_iter().filter_map(read)
    }

    let saved = Saved::deserialize(deserializer)?;
    Ok(stet_review::Settings {
        disabled: readable(saved.disabled).collect(),
        glossary: readable(saved.glossary).collect(),
    })
}

/// The current settings.
#[derive(Debug)]
pub struct Settings {
    values: Values,
    is_saved: bool,
}

impl Global for Settings {}

impl Settings {
    /// Reads the settings, and makes them available.
    pub fn load(cx: &mut App) {
        let values = stet_macos::read_text(KEY).map(|text| {
            let (values, is_complete) = Values::read(&text);
            if !is_complete {
                // The next change replaces the original.
                stet_macos::write_text(UNREADABLE_KEY, &text);
            }
            values
        });
        cx.set_global(Self {
            values: values.unwrap_or_default(),
            is_saved: true,
        });
    }

    /// Makes settings available that the app never saves.
    pub fn temporary(values: Values, cx: &mut App) {
        cx.set_global(Self {
            values,
            is_saved: false,
        });
    }

    /// Returns the current values.
    pub fn get(cx: &App) -> &Values {
        &cx.global::<Self>().values
    }

    /// Informs the observers without a change. The colors of a document depend on the
    /// appearance of macOS.
    pub fn touch(cx: &mut App) {
        cx.update_global::<Self, _>(|_, _| {});
    }

    /// Changes the values, and saves them.
    pub fn update(cx: &mut App, change: impl FnOnce(&mut Values)) {
        let mut values = Self::get(cx).clone();
        change(&mut values);
        if values == *Self::get(cx) {
            return;
        }
        let is_saved = cx.global::<Self>().is_saved;
        if is_saved {
            match serde_json::to_string(&values) {
                Ok(text) => stet_macos::write_text(KEY, &text),
                Err(error) => log::error!("the settings are not saved: {error}"),
            }
        }
        // The assignment informs the observers of the global.
        cx.set_global(Self { values, is_saved });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_folder_is_the_first() {
        let mut values = Values::default();
        for name in ["/a", "/b", "/a"] {
            values.remember(Path::new(name));
        }
        assert_eq!(values.folders, [Path::new("/a"), Path::new("/b")]);
        for number in 0..=FOLDER_LIMIT {
            values.remember(Path::new(&number.to_string()));
        }
        assert_eq!(values.folders.len(), FOLDER_LIMIT);
    }

    fn known(encoding: Encoding) -> KnownEncoding {
        KnownEncoding::new(encoding, b"text")
    }

    #[test]
    fn the_app_remembers_the_last_encodings() {
        let mut values = Values::default();
        let path = |number: usize| PathBuf::from(format!("/docs/{number}.md"));
        for number in 0..ENCODING_LIMIT {
            values.select_encoding(&path(number), known(Encoding::EucJp));
        }
        // The second selection for a file replaces the first one.
        values.select_encoding(&path(0), known(Encoding::Utf8));
        assert_eq!(values.encodings.len(), ENCODING_LIMIT);
        let selected = |values: &Values, number| {
            let known = values.selected_encoding(&path(number));
            known.map(|known| known.encoding)
        };
        assert_eq!(selected(&values, 0), Some(Encoding::Utf8));
        values.select_encoding(Path::new("/new.md"), known(Encoding::ShiftJis));
        assert_eq!(values.encodings.len(), ENCODING_LIMIT);
        assert_eq!(selected(&values, 1), None);
        assert_eq!(selected(&values, 2), Some(Encoding::EucJp));

        let text = serde_json::to_string(&values).unwrap();
        assert_eq!(Values::read(&text), (values, true));
    }

    #[test]
    fn an_encoding_of_an_older_version_has_no_file() {
        let text = r#"{"encodings":[{"path":"/a.md","encoding":"EucJp"}]}"#;
        let (values, is_complete) = Values::read(text);
        assert!(is_complete);
        let expected = KnownEncoding {
            encoding: Encoding::EucJp,
            fingerprint: Fingerprint::default(),
        };
        let path = Path::new("/a.md");
        assert_eq!(values.selected_encoding(path), Some(&expected));
    }

    #[test]
    fn an_encoding_follows_its_file() {
        let mut values = Values::default();
        for (path, encoding) in [
            ("/a.md", Encoding::EucJp),
            ("/docs/b.md", Encoding::Utf8),
            ("/new/b.md", Encoding::ShiftJis),
        ] {
            values.select_encoding(Path::new(path), known(encoding));
        }
        values.move_encodings(Path::new("/docs"), Path::new("/new"));
        values.move_encodings(Path::new("/a.md"), Path::new("/A.md"));
        let selected = values.encodings.iter();
        let selected: Vec<_> = selected
            .map(|selected| (&*selected.path, selected.known.clone()))
            .collect();
        let expected = [
            (Path::new("/A.md"), known(Encoding::EucJp)),
            (Path::new("/new/b.md"), known(Encoding::Utf8)),
        ];
        assert_eq!(selected, expected);
        // Another file can get the old name of a file.
        values.move_encodings(Path::new("/other.md"), Path::new("/A.md"));
        assert_eq!(values.selected_encoding(Path::new("/A.md")), None);
    }

    #[test]
    fn the_text_size_has_limits() {
        let mut values = Values::default();
        for _ in 0..20 {
            values.change_text_size(true);
        }
        assert_eq!(values.text_size, 25);
        for _ in 0..20 {
            values.change_text_size(false);
        }
        assert_eq!(values.text_size, 13);
        values.reset_text_size();
        assert_eq!(values.text_size, DEFAULT_TEXT_SIZE);
        values.text_size = 200;
        assert!((values.text_size() - 25.).abs() < f32::EPSILON);
    }

    #[test]
    fn a_damaged_value_keeps_the_others() {
        let expected = Values {
            uses_crlf: true,
            ..Values::default()
        };
        let text = r#"{"line_spacing":"Double","uses_crlf":true,"text_size":"big","new":1}"#;
        assert_eq!(Values::read(text), (expected.clone(), false));
        assert_eq!(Values::read("{"), (Values::default(), false));
        let text = r#"{"encodings":[{"path":"/a.md","encoding":"Future"}],"uses_crlf":true}"#;
        assert_eq!(Values::read(text), (expected.clone(), false));
        let text = serde_json::to_string(&expected).unwrap();
        assert_eq!(Values::read(&text), (expected, true));
        // A newer version of the app can have more settings.
        assert_eq!(Values::read(r#"{"new":1}"#), (Values::default(), true));
    }

    #[test]
    fn an_unknown_rule_keeps_the_glossary() {
        let text = r#"{"review":{"disabled":["future-rule","vague-word"],
            "glossary":[{"avoid":1},{"avoid":"app","prefer":"scheduler"}]}}"#;
        let (values, is_complete) = Values::read(text);
        assert!(!is_complete);
        let review = values.review;
        assert_eq!(
            review.disabled.into_iter().collect::<Vec<_>>(),
            [stet_review::Rule::VagueWord]
        );
        assert_eq!(review.glossary.len(), 1);
        assert_eq!(review.glossary[0].prefer, "scheduler");
    }
}
