//! Measures the index and the search of a folder.
//!
//! Usage: `cargo run --release --example measure_library [-- FOLDER]`
//!
//! Without a folder, the program writes 5,000 files with about 50 MB in total to a
//! temporary folder. With a folder, the program only reads it.

use std::{
    error::Error,
    fmt::Write as _,
    fs,
    hint::black_box,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use stet_core::{
    Control,
    export::{self, HtmlOptions},
    library::{FileKind, Index, Library, Page, SearchQuery},
    markdown::Markdown,
    statistics::Statistics,
};

const FOLDERS: usize = 100;
const FILES_PER_FOLDER: usize = 50;

/// The sections that make a file about 10 KB long.
const SECTIONS_PER_FILE: usize = 17;

/// The number of measurements of each operation.
const REPETITIONS: usize = 15;

/// The number of matches that the UI shows.
const LIMIT: usize = 2000;

/// The size of the document for the export and the statistics, in bytes.
const LONG_DOCUMENT: usize = 1024 * 1024;

fn main() -> Result<(), Box<dyn Error>> {
    let temporary;
    let folder = match std::env::args().nth(1) {
        Some(folder) => PathBuf::from(folder),
        None => {
            temporary = tempfile::tempdir()?;
            write_files(temporary.path())?;
            temporary.path().to_owned()
        }
    };
    let is_generated = std::env::args().nth(1).is_none();
    let control = Control::default();

    if is_generated {
        measure("list and read the files only", || read_files(&folder));
    }
    measure("open", || Library::open(&folder, &control).map(drop));
    let library = Library::open(&folder, &control)?;
    let index = library.index();
    print_size(&index);
    measure("index the text in memory", || {
        in_threads(index.files(), |file| {
            if let Some(page) = &file.page {
                let markdown = Markdown::parse(&page.text);
                black_box(Page::new(&file.path, &page.text, &markdown));
            }
        });
        Ok(())
    });

    if let Some(file) = index.files().iter().find(|file| file.page.is_some()) {
        let changed = [file.path.to_path_buf()];
        measure("update one file", || {
            library.update(&changed, &control).map(drop)
        });
        measure("backlinks", || {
            index.backlinks(&file.path, &control).map(drop)
        });
        let to = file.path.with_file_name("renamed.md");
        measure("plan a new name", || {
            index.rename(&file.path, &to, &control).map(drop)
        });
    }
    let broken = index.broken_links(&control)?.len();
    measure(&format!("find {broken} broken links"), || {
        index.broken_links(&control).map(drop)
    });
    let root = [index.root().to_owned()];
    measure("update everything", || {
        library.update(&root, &control).map(drop)
    });
    for (name, text, is_regex) in [
        ("search a common word", "section", false),
        ("search a rare word", "zyzzyva", false),
        ("search Japanese text", "設定を確認", false),
        ("search a regular expression", r"\b[a-z]+ing \w+ed\b", true),
    ] {
        for matches_whole_words in [false, true] {
            let query = SearchQuery {
                text: text.to_owned(),
                is_regex,
                matches_whole_words,
                ..SearchQuery::default()
            };
            let suffix = if matches_whole_words { ", words" } else { "" };
            measure(&format!("{name}{suffix}"), || {
                index.search(&query, LIMIT, &control).map(drop)
            });
        }
    }
    measure("find a file", || {
        black_box(index.find_files("guide 12", FileKind::Markdown, &[], 50));
        Ok(())
    });
    measure("tags", || {
        black_box(index.tags());
        Ok(())
    });

    if is_generated {
        let text = section(0, 0).repeat(LONG_DOCUMENT / section(0, 0).len());
        let markdown = Markdown::parse(&text);
        let page = Page::new(Path::new("long.md"), &text, &markdown);
        measure("export 1 MB as HTML", || {
            black_box(export::html_document(
                &page,
                &markdown,
                &HtmlOptions::default(),
            ));
            Ok(())
        });
        measure("count 1 MB", || {
            black_box(Statistics::of(&markdown, &(0..text.len())));
            Ok(())
        });
    }
    Ok(())
}

/// Reads the files without an index. An application that scans every opened file can
/// need most of the time.
fn read_files(folder: &Path) -> Result<(), stet_core::Error> {
    let walk = ignore::WalkBuilder::new(folder).build().flatten();
    let files = walk.map(|entry| entry.into_path()).collect::<Vec<_>>();
    in_threads(&files, |path| {
        // A folder has no text, and its error has no meaning here.
        let _ = black_box(fs::read(path));
    });
    Ok(())
}

/// Calls `action` for each item with one thread for each processor.
fn in_threads<T: Sync>(items: &[T], action: impl Fn(&T) + Sync) {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for chunk in items.chunks(items.len().div_ceil(threads).max(1)) {
            scope.spawn(|| chunk.iter().for_each(&action));
        }
    });
}

fn write_files(root: &Path) -> std::io::Result<()> {
    for folder in 0..FOLDERS {
        let path = root.join(format!("part-{folder}"));
        fs::create_dir(&path)?;
        for file in 0..FILES_PER_FOLDER {
            let number = folder * FILES_PER_FOLDER + file;
            let mut text =
                format!("---\ntitle: Guide {number}\ntags: [docs, part-{folder}]\n---\n\n");
            for index in 0..SECTIONS_PER_FILE {
                text.push_str(&section(number, index));
            }
            fs::write(path.join(format!("guide-{number}.md")), text)?;
        }
    }
    Ok(())
}

/// Returns a section with two links that work and, in some files, one broken link.
fn section(number: usize, index: usize) -> String {
    let next = (number + index + 1) % (FOLDERS * FILES_PER_FOLDER);
    let folder = next / FILES_PER_FOLDER;
    let mut text = format!(
        "## Section {index} of the guide\n\n\
         This section explains how the tool reads the settings and how it writes the results. \
         See [the next guide](../part-{folder}/guide-{next}.md#section-1-of-the-guide) or \
         [[guide-{next}|the same page]] before you start using shared folders.\n\n\
         この節では、設定を確認してから結果を書き出す手順を説明します。`config.toml` の値を変えた場合は、\
         アプリケーションを起動し直します。 #設定\n\n\
         - Open the folder with **the documents**.\n- Select a file, and read its headings.\n\n\
         ```rust\nfn main() {{\n    println!(\"{number}\");\n}}\n```\n\n"
    );
    if number % 50 == 0 && index == 0 {
        let _ = writeln!(text, "This [link](guide-{number}x.md) is broken.\n");
    }
    text
}

fn print_size(index: &Index) {
    let pages = index.files().iter().filter_map(|file| file.page.as_ref());
    let (mut count, mut bytes, mut links) = (0, 0, 0);
    for page in pages {
        count += 1;
        bytes += page.text.len();
        links += page.links.len();
    }
    println!(
        "{} files, {count} pages, {bytes} bytes, {links} links, {} problems",
        index.files().len(),
        index.problems().len()
    );
}

/// Prints the median and the longest time.
fn measure(name: &str, mut action: impl FnMut() -> Result<(), stet_core::Error>) {
    let mut times = Vec::<Duration>::new();
    for _ in 0..REPETITIONS {
        let start = Instant::now();
        if let Err(error) = action() {
            println!("{name}: {error}");
            return;
        }
        times.push(start.elapsed());
    }
    times.sort_unstable();
    let (median, longest) = (times[times.len() / 2], times[times.len() - 1]);
    println!("{name}: median {median:.1?}, longest {longest:.1?}");
}
