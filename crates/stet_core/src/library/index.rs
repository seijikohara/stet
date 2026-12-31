//! The files of a folder, and the parts of their text.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use unicode_normalization::UnicodeNormalization as _;

use super::{
    Destination, Excerpt, Page, PageLink, excerpt,
    page::file_stem,
    scan::{self, Found, Listing},
};
use crate::{
    Control, Error,
    document::{Contents, Encoding, Fingerprint, Hint, KnownEncoding, read_bytes},
    markdown::Markdown,
    parallel,
};

const MARKDOWN_EXTENSIONS: [&str; 3] = ["md", "markdown", "mdx"];

const IMAGE_EXTENSIONS: [&str; 12] = [
    "png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "heic", "bmp", "tif", "tiff", "ico",
];

/// The folder that marks the root of a repository.
const REPOSITORY_MARK: &str = ".git";

/// The kind of a file, which depends only on its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// `.md`, `.markdown`, or `.mdx`
    Markdown,
    /// A file that an image link can show.
    Image,
    /// Another file.
    Other,
}

impl FileKind {
    /// Returns the kind of the file with this name.
    pub fn of(path: &Path) -> Self {
        let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
        let is_in = |extensions: &[&str]| extensions.iter().any(|known| extension == *known);
        if is_in(&MARKDOWN_EXTENSIONS) {
            Self::Markdown
        } else if is_in(&IMAGE_EXTENSIONS) {
            Self::Image
        } else {
            Self::Other
        }
    }
}

/// A file of the folder.
#[derive(Clone, Debug)]
pub struct File {
    /// The path.
    pub path: Arc<Path>,
    /// The kind.
    pub kind: FileKind,
    /// The text of a Markdown file. A symbolic link and a file in
    /// [`Index::problems`] have no page.
    pub page: Option<Arc<Page>>,
    /// The encoding of the page.
    pub encoding: Encoding,
    /// The encoding for the bytes of the page if an entry of [`Encodings`] decided it. The
    /// value is `None` when the bytes decide the same encoding on their own.
    pub(super) known: Option<KnownEncoding>,
    stamp: Stamp,
}

/// The properties that change when an application writes a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    length: u64,
}

impl PartialEq for File {
    /// A file that an application wrote again without a change is equal.
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.page == other.page
            && self.encoding == other.encoding
            && self.known == other.known
    }
}

impl File {
    /// Returns the title of the page, or the name of the file without its extension.
    pub fn title(&self) -> String {
        self.page
            .as_ref()
            .map_or_else(|| file_stem(&self.path), |page| page.title.clone())
    }
}

/// A file or a folder that the index does not contain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The file or the folder.
    pub path: Arc<Path>,
    /// The explanation for the user.
    pub message: String,
    /// The possible encodings of the file if its bytes do not decide between them. The more
    /// likely one is first. The list is empty for each other problem.
    pub encodings: Vec<Encoding>,
}

impl Problem {
    /// Returns whether the bytes of the file do not decide its encoding.
    pub const fn is_uncertain(&self) -> bool {
        !self.encodings.is_empty()
    }
}

/// A link to a page from another page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlink {
    /// The page with the link.
    pub path: Arc<Path>,
    /// The link.
    pub link: PageLink,
    /// The line with the link.
    pub excerpt: Excerpt,
}

/// A tag and the number of its files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagCount {
    /// The name as the first file writes it.
    pub name: String,
    /// The number of files with the tag.
    pub files: usize,
}

/// The encodings that the application knows for some files. The bytes of a file do not
/// always decide its encoding. After another application changed the file, a Japanese entry
/// stays only for a file without Japanese text, or it makes a short text uncertain.
pub type Encodings = HashMap<PathBuf, KnownEncoding>;

/// The files of a folder at one time.
///
/// The index contains the text of the files on the disk, not the text that the user
/// did not save yet. A copy shares the memory of the pages.
#[derive(Clone, Debug)]
pub struct Index {
    pub(super) root: Arc<Path>,
    /// The root of the Git repository around the folder. GitHub starts the targets
    /// with a slash there.
    pub(super) repository: Option<Arc<Path>>,
    /// The file when the user did not open a folder.
    single: Option<Arc<Path>>,
    files: Vec<File>,
    folders: Vec<Arc<Path>>,
    problems: Vec<Problem>,
    /// The names of the files and the folders. The index of the same files with other
    /// text shares them.
    pub(super) names: Arc<Names>,
}

/// The ways to find a file by a name. All numbers are indexes of the files or the
/// folders, and all texts are the results of [`key`].
#[derive(Debug, Default)]
pub(super) struct Names {
    pub files: HashMap<String, Vec<usize>>,
    pub folders: HashMap<String, Vec<usize>>,
    /// The files for each name. A Markdown file also has its name without the
    /// extension.
    pub file_names: HashMap<String, Vec<usize>>,
    /// The name of each file without its extension.
    pub stems: Vec<String>,
}

impl Names {
    fn new(files: &[File], folders: &[Arc<Path>]) -> Self {
        let mut names = Self::default();
        for (index, file) in files.iter().enumerate() {
            names.files.entry(key(&file.path)).or_default().push(index);
            let name = file.path.file_name().map_or(Path::new(""), Path::new);
            let stem = key(Path::new(name.file_stem().unwrap_or_default()));
            let mut add = |name| names.file_names.entry(name).or_default().push(index);
            add(key(name));
            if file.kind == FileKind::Markdown {
                add(stem.clone());
            }
            names.stems.push(stem);
        }
        for (index, folder) in folders.iter().enumerate() {
            names.folders.entry(key(folder)).or_default().push(index);
        }
        names
    }
}

impl PartialEq for Index {
    fn eq(&self, other: &Self) -> bool {
        // The other fields depend on these fields.
        self.root == other.root
            && self.single == other.single
            && self.files == other.files
            && self.folders == other.folders
            && self.problems == other.problems
    }
}

impl Index {
    pub(super) fn read(
        path: &Path,
        encodings: &Encodings,
        control: &Control,
    ) -> Result<Self, Error> {
        let path = path
            .canonicalize()
            .map_err(|source| scan::read_error(path, source))?;
        let is_file = path.is_file();
        let root = if is_file {
            path.parent().unwrap_or(&path)
        } else {
            &path
        };
        let repository = root
            .ancestors()
            .find(|folder| folder.join(REPOSITORY_MARK).exists());
        let index = Self {
            root: root.into(),
            repository: repository.map(Arc::from),
            single: is_file.then(|| path.as_path().into()),
            files: Vec::new(),
            folders: Vec::new(),
            problems: Vec::new(),
            names: Arc::default(),
        };
        index.updated(std::slice::from_ref(&path), encodings, control)
    }

    /// Returns the index after changes of the files. An entry of `encodings` has an effect
    /// on the text of a file when the function reads the file again.
    pub(super) fn updated(
        &self,
        changed: &[PathBuf],
        encodings: &Encodings,
        control: &Control,
    ) -> Result<Self, Error> {
        let mut changed = changed
            .iter()
            .filter_map(|path| self.affected(path))
            .collect::<Vec<_>>();
        changed.sort();
        changed.dedup();
        if changed.is_empty() {
            return Ok(self.clone());
        }
        let listing = match &self.single {
            Some(path) => scan::list_file(path),
            None => match self.known_files(&changed) {
                Some(files) => Listing {
                    files,
                    ..Listing::default()
                },
                None => scan::list(&self.root, &changed, control)?,
            },
        };
        let is_below = |path: &Path| changed.iter().any(|changed| path.starts_with(changed));
        let Listing {
            files: found,
            folders,
            mut problems,
        } = listing;
        let read = parallel::map(&found, control, |found| {
            // The time of the file can have too little precision for two fast changes.
            let is_exact = changed.contains(&found.path);
            self.read_file(found, encodings.get(&found.path), is_exact)
        })?;

        let mut files = self.files.clone();
        files.retain(|file| !is_below(&file.path));
        for (file, problem) in read {
            files.push(file);
            problems.extend(problem);
        }
        let kept = |problem: &&Problem| !is_below(&problem.path);
        problems.extend(self.problems.iter().filter(kept).cloned());
        let mut folders = folders
            .into_iter()
            .map(|folder| Arc::from(folder.as_path()))
            .collect::<Vec<_>>();
        let kept = |folder: &&Arc<Path>| !is_below(folder);
        folders.extend(self.folders.iter().filter(kept).cloned());
        Ok(self.with_files(files, folders, problems))
    }

    /// Returns the path to visit after a change.
    fn affected(&self, changed: &Path) -> Option<PathBuf> {
        let changed = if changed.starts_with(&self.root) {
            changed.to_owned()
        } else {
            // The path can contain a symbolic link to the root.
            let folder = changed.parent()?.canonicalize().ok()?;
            folder.join(changed.file_name()?)
        };
        if let Some(single) = &self.single {
            return (**single == *changed || self.root.starts_with(&changed))
                .then(|| single.to_path_buf());
        }
        let affected = scan::affected(&self.root, &changed)?;
        // The folder of a deleted file can also be gone.
        let is_first_gone =
            |path: &&Path| **path == *self.root || path.parent().is_some_and(Path::exists);
        affected.ancestors().find(is_first_gone).map(Path::to_owned)
    }

    /// Returns the files when the index contains all of them already. A walk is much
    /// slower, because it opens every folder next to a changed file.
    fn known_files(&self, changed: &[PathBuf]) -> Option<Vec<Found>> {
        let files = changed.iter().map(|path| {
            let is_known = self.file(path).is_some_and(|file| *file.path == **path);
            let is_link = fs::symlink_metadata(path).ok()?.is_symlink();
            (is_known && path.is_file()).then(|| Found {
                path: path.clone(),
                is_link,
            })
        });
        files.collect()
    }

    fn read_file(
        &self,
        found: &Found,
        known: Option<&KnownEncoding>,
        is_changed: bool,
    ) -> (File, Option<Problem>) {
        let kind = FileKind::of(&found.path);
        let mut file = File {
            path: found.path.as_path().into(),
            kind,
            page: None,
            encoding: Encoding::default(),
            known: None,
            stamp: Stamp::default(),
        };
        if kind != FileKind::Markdown || found.is_link {
            return (file, None);
        }
        if let Ok(metadata) = fs::metadata(&found.path) {
            file.stamp = Stamp {
                modified: metadata.modified().ok(),
                length: metadata.len(),
            };
        }
        let old = self
            .file(&found.path)
            .filter(|old| old.path == file.path)
            .and_then(|old| Some((old, old.page.as_ref()?)));
        if let Some((old, page)) = old
            && old.stamp == file.stamp
            && !is_changed
        {
            file.page = Some(Arc::clone(page));
            file.encoding = old.encoding;
            file.known.clone_from(&old.known);
            return (file, None);
        }
        match read(&found.path, known) {
            Ok((contents, known)) => {
                file.encoding = contents.format.encoding;
                file.known = known;
                file.page = Some(match old {
                    Some((_, page)) if page.text == contents.text() => Arc::clone(page),
                    _ => {
                        let markdown = Markdown::parse(contents.text());
                        Arc::new(Page::new(&found.path, contents.text(), &markdown))
                    }
                });
                (file, None)
            }
            Err(error) => {
                let problem = Problem {
                    path: Arc::clone(&file.path),
                    message: error.to_string(),
                    encodings: match error {
                        Error::UncertainEncoding(encodings) => encodings,
                        _ => Vec::new(),
                    },
                };
                (file, Some(problem))
            }
        }
    }

    /// Returns an index of the same folder with other files.
    pub(super) fn with_files(
        &self,
        mut files: Vec<File>,
        mut folders: Vec<Arc<Path>>,
        mut problems: Vec<Problem>,
    ) -> Self {
        // The files that did not change are in order already, so a stable sort needs only
        // a few comparisons.
        files.sort_by(|first, second| first.path.cmp(&second.path));
        folders.sort();
        folders.dedup();
        problems.sort_unstable_by(|first, second| first.path.cmp(&second.path));
        problems.dedup();
        let has_same_paths = folders == self.folders
            && files.len() == self.files.len()
            && files
                .iter()
                .zip(&self.files)
                .all(|(file, old)| file.path == old.path);
        let names = if has_same_paths {
            Arc::clone(&self.names)
        } else {
            Arc::new(Names::new(&files, &folders))
        };
        Self {
            root: Arc::clone(&self.root),
            repository: self.repository.clone(),
            single: self.single.clone(),
            files,
            folders,
            problems,
            names,
        }
    }

    /// Returns the folder. For one file, it is the folder that contains the file.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the path below the root for the user.
    pub fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    }

    /// Returns the files in the order of their paths. The files of a folder are next
    /// to each other.
    pub fn files(&self) -> &[File] {
        &self.files
    }

    /// Returns the folders below the root in the order of their paths, with the empty
    /// ones.
    pub fn folders(&self) -> &[Arc<Path>] {
        &self.folders
    }

    /// Returns the files and the folders that the operating system or the encoding
    /// does not let Stet read.
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Returns the file with a path.
    pub fn file(&self, path: &Path) -> Option<&File> {
        self.file_with_case(path).map(|(file, _)| file)
    }

    /// Returns the file, and whether the path has the same case.
    pub(super) fn file_with_case(&self, path: &Path) -> Option<(&File, bool)> {
        let indexes = self.names.files.get(&key(path))?;
        let files = || indexes.iter().map(|index| &self.files[*index]);
        files()
            .find(|file| is_same_path(&file.path, path))
            .map(|file| (file, true))
            .or_else(|| files().next().map(|file| (file, false)))
    }

    /// Returns the files with the key of their name without the extension.
    pub(super) fn files_with_stems(&self) -> impl Iterator<Item = (&File, &str)> {
        let stems = self.names.stems.iter().map(String::as_str);
        self.files.iter().zip(stems)
    }

    /// Returns the files with a page.
    pub(super) fn pages(&self) -> Vec<(&Arc<Path>, &Arc<Page>)> {
        let files = self.files_with_pages().into_iter();
        files.map(|(file, page)| (&file.path, page)).collect()
    }

    /// Returns the files with a page, for a function that needs their encoding.
    pub(super) fn files_with_pages(&self) -> Vec<(&File, &Arc<Page>)> {
        let files = self.files.iter();
        files
            .filter_map(|file| Some((file, file.page.as_ref()?)))
            .collect()
    }

    /// Returns the links to a file from the other pages.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Canceled`] after a cancellation.
    pub fn backlinks(&self, path: &Path, control: &Control) -> Result<Vec<Backlink>, Error> {
        let links = parallel::map(&self.pages(), control, |(from, page)| {
            if is_same_path(from, path) {
                return Vec::new();
            }
            let links = page.links.iter().filter(|link| {
                let destination = self.resolve(from, link.kind, &link.target);
                matches!(destination, Destination::File { path: to, .. } if is_same_path(&to, path))
            });
            links
                .flat_map(|link| {
                    let excerpts = excerpt::excerpts(&page.text, std::slice::from_ref(&link.range));
                    excerpts.into_iter().map(|excerpt| Backlink {
                        path: Arc::clone(from),
                        link: link.clone(),
                        excerpt,
                    })
                })
                .collect()
        })?;
        Ok(links.concat())
    }

    /// Returns the tags in alphabetical order.
    pub fn tags(&self) -> Vec<TagCount> {
        let mut counts = BTreeMap::<String, TagCount>::new();
        for (_, page) in self.pages() {
            let tags = page.tags.iter().map(|tag| (tag_key(&tag.name), tag));
            for (key, tag) in tags.collect::<BTreeMap<_, _>>() {
                let count = counts.entry(key).or_insert_with(|| TagCount {
                    name: tag.name.clone(),
                    files: 0,
                });
                count.files += 1;
            }
        }
        counts.into_values().collect()
    }

    /// Returns the files with a tag, or with a tag below it such as `tag/part`.
    pub fn files_with_tag(&self, name: &str) -> Vec<Arc<Path>> {
        let name = tag_key(name);
        let has_tag = |page: &Page| {
            page.tags.iter().any(|tag| {
                let tag = tag_key(&tag.name);
                tag.strip_prefix(&name)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        };
        let pages = self.pages().into_iter();
        pages
            .filter(|(_, page)| has_tag(page))
            .map(|(path, _)| Arc::clone(path))
            .collect()
    }
}

/// Reads a file. The second result is the encoding for the bytes of the file if the function
/// needed `known` to find it.
fn read(
    path: &Path,
    known: Option<&KnownEncoding>,
) -> Result<(Contents, Option<KnownEncoding>), Error> {
    let bytes = read_bytes(path)?;
    let Some(known) = known else {
        return Ok((Contents::decode(bytes, Hint::None)?, None));
    };
    let alone = Contents::decode(bytes.clone(), Hint::None);
    let alone = alone.map(|contents| (contents.format.encoding, contents));
    let fingerprint = match alone {
        // The fingerprint of a long file needs some time.
        Ok((encoding, contents)) if encoding == known.encoding => return Ok((contents, None)),
        _ => Fingerprint::of(&bytes),
    };
    let contents = Contents::decode(bytes, known.hint(&fingerprint))?;
    let encoding = contents.format.encoding;
    let is_same = alone.is_ok_and(|(alone, _)| alone == encoding);
    let known = (!is_same).then_some(KnownEncoding {
        encoding,
        fingerprint,
    });
    Ok((contents, known))
}

fn tag_key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

/// Returns a text that is equal for two paths when macOS finds the same file.
///
/// Another application can write a Japanese name in the decomposed form.
pub(super) fn key(path: &Path) -> String {
    let path = path.to_string_lossy();
    if path.is_ascii() {
        path.to_ascii_lowercase()
    } else {
        path.nfc().collect::<String>().to_lowercase()
    }
}

/// Returns whether two paths differ at most in the form of their characters.
pub(super) fn is_same_path(first: &Path, second: &Path) -> bool {
    first == second || {
        let (first, second) = (first.to_string_lossy(), second.to_string_lossy());
        !(first.is_ascii() && second.is_ascii()) && first.nfc().eq(second.nfc())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::Folder;

    #[test]
    fn reads_the_markdown_files() {
        let folder = Folder::new(&[
            ("b.MD", "# B"),
            ("a/a.markdown", "text"),
            ("a/c.mdx", "# C"),
            ("a.txt", "# Not Markdown"),
            ("a/x.PNG", ""),
        ]);
        let index = folder.open().index();
        let files = index
            .files()
            .iter()
            .map(|file| (index.relative(&file.path), file.kind, file.title()))
            .collect::<Vec<_>>();
        let expected = [
            ("a/a.markdown", FileKind::Markdown, "a"),
            ("a/c.mdx", FileKind::Markdown, "C"),
            ("a/x.PNG", FileKind::Image, "x"),
            ("a.txt", FileKind::Other, "a"),
            ("b.MD", FileKind::Markdown, "B"),
        ];
        let expected = expected.map(|(path, kind, title)| (path.into(), kind, title.into()));
        assert_eq!(files, expected);
        assert_eq!(index.folders().len(), 1);
    }

    #[test]
    fn a_file_with_another_encoding_is_a_problem() {
        let folder = Folder::new(&[("a.md", "")]);
        // The files contain `あ` in Shift_JIS, and `é` in Windows-1252.
        fs::write(folder.path("japanese.md"), [0x82, 0xA0]).unwrap();
        fs::write(folder.path("latin.md"), [0xE9]).unwrap();
        let library = folder.open();
        let index = library.index();
        let page = |name: &str| index.file(&folder.path(name)).unwrap().page.clone();
        assert_eq!(page("japanese.md").unwrap().text, "あ");
        assert!(page("latin.md").is_none());
        assert_eq!(index.problems().len(), 1);
        assert!(index.problems()[0].message.contains("UTF-8"));
        folder.write("latin.md", "é");
        assert!(folder.update(&library, &["latin.md"]));
        assert_eq!(library.index().problems(), []);
    }

    #[test]
    fn finds_the_links_to_a_page() {
        let folder = Folder::new(&[
            ("a.md", "[self](a.md)\n"),
            ("b.md", "one\n\nSee [a](./a.md#x) and [[A]].\n"),
            ("c/d.md", "[a][1]\n\n[1]: ../a.md\n"),
            ("c/a.md", "[other](a.md)\n"),
            ("e.md", "[a](https://a.example/a.md) `[[a]]`\n"),
        ]);
        let index = folder.open().index();
        let links = index
            .backlinks(&folder.path("a.md"), &Control::default())
            .unwrap();
        let links = links
            .iter()
            .map(|found| {
                let marked = &found.excerpt.text[found.excerpt.matches[0].clone()];
                (index.relative(&found.path), found.excerpt.line, marked)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            links,
            [
                ("b.md".into(), 3, "[a](./a.md#x)"),
                ("b.md".into(), 3, "[[A]]"),
                ("c/d.md".into(), 3, "[1]: ../a.md"),
            ]
        );
    }

    #[test]
    fn counts_the_files_of_a_tag() {
        let folder = Folder::new(&[
            ("a.md", "---\ntags: [Rust]\n---\n#rust #日本語"),
            ("b.md", "#rust/gui #rusty"),
        ]);
        let index = folder.open().index();
        let tags = index.tags().into_iter();
        let tags = tags.map(|tag| (tag.name, tag.files)).collect::<Vec<_>>();
        let expected = [("rust", 1), ("rust/gui", 1), ("rusty", 1), ("日本語", 1)];
        assert_eq!(tags, expected.map(|(name, files)| (name.to_owned(), files)));
        assert_eq!(index.files_with_tag("RUST").len(), 2);
        assert_eq!(index.files_with_tag("rusty").len(), 1);
    }
}
