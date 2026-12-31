<div align="center">

<img src="docs/images/icon.png" alt="" width="112">

# Stet

**A Markdown editor that proofreads your text and changes nothing else**

[![CI](https://github.com/seijikohara/stet/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/seijikohara/stet/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/seijikohara/stet?label=release)](https://github.com/seijikohara/stet/releases/latest)
[![License](https://img.shields.io/github/license/seijikohara/stet)](LICENSE)

[Install](#install) | [User guide](docs/guide.md) | [Contribute](CONTRIBUTING.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/review-dark.png">
  <img src="docs/images/review-light.png" alt="A document with red proofreading marks in the margin, and a card that suggests “To” for “In order to”">
</picture>

Stet is a Markdown editor for Macs with Apple silicon.
It is a native app, written in Rust. [GPUI](https://gpui.rs) draws the window on the GPU.

Proofreaders write "stet" next to a correction that they withdraw. It means "let it stand".
In the app, **Stet** is the command that keeps your text as it is.

- **Small changes:** A save changes only the places that you edited. Your line breaks, your list signs, and the spaces in your tables stay the same.
- **One view:** You see the finished document while you write. The Markdown signs appear only at the text that you edit.
- **Review:** Stet marks long sentences, vague words, and mixed spellings with proofreading marks. It reviews English and Japanese.
- **Your decision:** Each mark explains the problem. Apply the suggestion, or keep your text.
- **Links:** Stet lists the broken links of a folder. If you rename a file, Stet corrects the links to it.
- **Replace in a folder:** Stet shows each changed line before it replaces text in all documents. One command restores the files.
- **Export:** Stet prints a document, and it writes HTML and PDF files. The files contain the images of your Mac.
- **Ordinary files:** Stet works with the folders and the Markdown files that you have. It adds no files to them.
- **Offline:** Stet does not use the network. Your text stays on your Mac. [Privacy](#privacy) gives the details.

## Install

You need a Mac with Apple silicon and macOS 14 or later.
Stet does not support Macs with an Intel processor.
Development and tests use macOS 26 on Apple M2 Pro. Earlier versions are untested.

### Install with Homebrew

1. Run this command:

   ```sh
   brew install --cask seijikohara/tap/stet
   ```

2. [Approve the app](#approve-the-app).

To update the app, run `brew upgrade --cask stet`.
The cask contains a new release within one day.

To remove the app, run `brew uninstall --cask stet`.
With the option `--zap`, Homebrew also removes your settings, your drafts, and the list of the places that you kept.

For the nightly build, use the cask `seijikohara/tap/stet@nightly` instead.
It contains the latest commit of the `develop` branch.
A nightly build has no version for Homebrew, so `brew upgrade` skips it unless you name the cask.
You can install only one of the two casks.

### Install without Homebrew

1. Download one of these builds:

   | Build | Content | Download |
   | --- | --- | --- |
   | Release | The latest release, from the `main` branch | [`Stet-arm64.zip`](https://github.com/seijikohara/stet/releases/latest/download/Stet-arm64.zip) |
   | Nightly | The latest commit of the `develop` branch | [`Stet-nightly-arm64.zip`](https://github.com/seijikohara/stet/releases/download/nightly/Stet-nightly-arm64.zip) |

2. Open the archive, and move **Stet** to the **Applications** folder.
3. [Approve the app](#approve-the-app).

To update the app, repeat these steps. Stet does not update itself.

### Approve the app

Apple has not notarized Stet, so macOS blocks the first start.
Notarization needs a paid Apple Developer account, which this project does not have.
Approve the app only if you trust this repository:

1. Open **Stet**. In the warning, select **Done**, not **Move to Trash**.
2. Open **System Settings**, and select **Privacy & Security**.
3. Scroll down to **Security**, and select **Open Anyway** next to the message about Stet. The button disappears about one hour after step 1.
4. Enter your login password.

macOS asks again after each update, because it cannot recognize two builds as the same app.
[Apple describes these steps](https://support.apple.com/en-us/102445) in more detail.

### Verify the download

GitHub signs a record of the origin of each build.
To make sure that this repository produced your download, run this command before you open the archive:

```sh
gh attestation verify Stet-arm64.zip --repo seijikohara/stet
```

For the nightly build, use the name of its archive.
If the command reports an error, delete the archive and download it again.

## First steps

Drop a folder or a Markdown file on the window of Stet:

| Goal | Action |
| --- | --- |
| Open a folder | Press <kbd>⌥⌘O</kbd> |
| Open a document by its name | Press <kbd>⌘P</kbd>, and type a part of the name |
| See the next finding of the review | Press <kbd>⌘;</kbd> |
| Accept the suggestion | Press <kbd>⌘Return</kbd> |
| Keep your text | Press <kbd>⌥⌘Return</kbd> |
| Hide the marks of the review | Press <kbd>⇧⌘R</kbd> |
| Find the broken links of the folder | Press <kbd>⌘3</kbd> |
| Search in all documents | Press <kbd>⇧⌘F</kbd> |
| Fade everything except the current paragraph | Press <kbd>⇧⌘D</kbd> |
| Find a command | Press <kbd>⌘K</kbd> |

Stet saves a document one second after your last change. You can turn this off in the settings.

The [user guide](docs/guide.md) explains the editor, all rules of the review, the settings, and all keyboard shortcuts.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/links-dark.png">
  <img src="docs/images/links-light.png" alt="The list of three broken links on the left, a document, and the links to and from the document on the right">
</picture>

## Privacy

Stet does not use the network. It has no account, no telemetry, and no search for updates.
The review runs on your Mac with fixed rules. The spelling check uses the dictionaries of macOS.

- **Links:** If you open an external link, Stet passes its address to your web browser.
- **Images:** Stet shows only image files on your Mac. For an image on the Internet, it shows the address as text.
- **Exported pages:** An exported page can contain an address of an image on the Internet. The browser of the reader then loads this image.

Stet stores its data in these places:

| Content | Location |
| --- | --- |
| Documents without a file | `~/Library/Application Support/Stet/Drafts` |
| The places that you kept in the review | `~/Library/Application Support/Stet/kept.json` |
| The settings, the last session, and the encodings that you selected for files | `~/Library/Preferences/io.github.seijikohara.stet.plist` |

## Performance

| Measurement | Value |
| --- | --- |
| Time to process one typed character in a document of 1 MB | Median 7 to 8 ms, longest 11 ms |
| Time to index a folder with 5,000 files | Median 0.3 s, longest 0.5 s |
| Memory with an open folder | 31 MB |
| CPU time in 10 minutes without use | 0.01 seconds |
| Size of the app | 25 MB |

The values come from a release build on December 31, 2026. These conditions apply:

- **Mac:** Apple M2 Pro with 32 GB of memory and macOS 26.7.5.
- **Typed character:** The time ends when the frame is ready for the GPU. It does not include the work of the GPU.
- **Index:** The 5,000 files contain about 50 MB of text.
- **Memory:** The physical footprint that the command `footprint` reports.
- **Open folder:** A folder with 100 files, and one open document. The display slept during the measurement.

## Limits

- **Review:** The review uses rules, and it does not check the grammar. It can miss a problem, and it can mark a correct sentence.
- **Spelling:** The [spelling check](docs/guide.md#check-the-spelling) is off at first, because it also marks technical terms. It skips Japanese text.
- **Undo in a folder:** You can undo only the last replacement in the folder or the last rename, until Stet quits or opens another folder.
- **Print:** Printed pages and PDF files do not contain images from the Internet. A PDF file has the default paper size of macOS.
- **Rename:** In HTML, Stet corrects only `<a href>` and `<img src>`. It does not list broken links in HTML.
- **Changes by other apps:** Stet merges them line by line. If you and another app change the same line, you select a version.
- **Hard links:** A save replaces the file, so other hard links keep the old text. Symbolic links continue to work.
- **Encoding:** Stet opens files in UTF-8, UTF-16 with a byte order mark, Shift_JIS, and EUC-JP. It opens no other [encodings](docs/guide.md#encodings).
- **Callouts:** All callouts with a name that GitHub does not know have the same color. The signs `+` and `-` of Obsidian do not fold a callout.
- **Writing direction:** Stet does not support languages that people write from right to left.
- **Long paragraphs:** The editor becomes slow in a paragraph of about 100 KB without a line break.
- **Screen readers:** VoiceOver reads the Markdown source. Above 128 KB, it reaches only the text around the insertion point.
- **Memory:** Stet keeps the text of the open folder in memory.
- **Window:** Stet has one window with one folder. Several documents can be open at the same time.
- **Languages:** The app is available only in English.
- **Not included:** Stet has no formulas, no Mermaid diagrams, no plugins, and no synchronization.

## Prior art

| Project | Idea |
| --- | --- |
| [Typora](https://typora.io) | One view that shows the finished document while you write |
| [Obsidian](https://obsidian.md) | A folder of Markdown files with `[[links]]`, and links that follow a renamed file |

Stet is an independent project. It contains no code from these products.

## License

Stet uses the [MIT license](LICENSE).
The app bundle contains the licenses of all dependencies in `Contents/Resources/ThirdPartyLicenses.txt`.
