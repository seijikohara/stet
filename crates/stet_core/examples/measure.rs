//! Measures the time of one keystroke in a long document.
//!
//! Usage: `cargo run --release --example measure -- FILE`

use std::{hint::black_box, path::PathBuf, time::Instant};

use stet_core::{
    document::{Contents, Document, Replacement},
    editing,
    highlight::highlight,
    markdown::Markdown,
};

/// The keystrokes that the program measures.
const KEYSTROKES: usize = 200;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("pass the path of a Markdown file")?;
    let mut document = Document::new(Contents::read(&path)?);
    let mut markdown = Markdown::parse(document.text());
    println!(
        "{} bytes, {} blocks",
        document.text().len(),
        markdown.blocks().len()
    );

    document.move_to(document.text().len() / 2, false);
    measure("edit", || document.replace(None, "x"));
    measure("parse", || {
        black_box(Markdown::parse(document.text()));
    });
    measure("edit and update", || {
        document.replace(None, "x");
        black_box(markdown.update(document.text()));
    });
    let selection = document.selection().range();
    measure("convert to UTF-16 and back", || {
        black_box(document.from_utf16(&document.to_utf16(&selection)));
    });
    measure("present 50 blocks", || {
        let first = markdown.block_at(selection.start);
        for block in markdown.blocks().iter().skip(first).take(50) {
            for line in block.lines() {
                black_box(block.present(line, false));
            }
        }
    });
    measure("highlight every code block", || {
        for block in markdown.blocks() {
            black_box(highlight(block));
        }
    });
    measure("line break command", || {
        black_box(editing::insert_line_break(&document, &markdown));
    });
    measure("merge one changed line", || {
        let mut disk = document.saved_contents();
        disk.replace(&[Replacement::new(0..0, "x")]);
        let mut document = document.clone();
        document.merge(disk);
        black_box(document);
    });
    Ok(())
}

/// Prints the median and the longest time.
fn measure(name: &str, mut action: impl FnMut()) {
    let mut times = (0..KEYSTROKES)
        .map(|_| {
            let start = Instant::now();
            action();
            start.elapsed()
        })
        .collect::<Vec<_>>();
    times.sort_unstable();
    let longest = times[times.len() - 1];
    println!(
        "{name}: median {:?}, longest {longest:?}",
        times[times.len() / 2]
    );
}
