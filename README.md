<div align="center">

<img src="docs/images/icon.png" alt="Icon of Stet" width="112">

# Stet

**A Markdown editor that proofreads your text and changes nothing else**

[![CI](https://github.com/seijikohara/stet/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/seijikohara/stet/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/seijikohara/stet?label=release)](https://github.com/seijikohara/stet/releases/latest)
[![License](https://img.shields.io/github/license/seijikohara/stet)](LICENSE)

[Install](#install) | [First steps](#first-steps) | [Privacy](#privacy) | [Performance](#performance) | [Limits](#limits) | [User guide](docs/guide.md) | [Contribute](CONTRIBUTING.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/review-dark.png">
  <img src="docs/images/review-light.png" alt="A document with red proofreading marks in the margin. A card suggests “To” for “In order to”. The files are on the left, and six findings are on the right.">
</picture>

Stet is a Markdown editor for Macs with Apple silicon.

- **Small changes:** A save changes only the places that you edited. Your line breaks, your list signs, and the spaces in your tables stay the same.
- **One view:** You see the finished document while you write. The Markdown signs appear only at the text that you edit.
- **Review:** Stet marks long sentences, vague words, and mixed spellings with proofreading marks. The review reads English and Japanese.
- **Your decision:** Each mark explains the problem. Apply the suggestion, or keep your text.
- **Spelling:** Stet can also mark the words that the dictionaries of macOS do not contain.
- **Links:** Stet lists the broken links of a folder. If you rename a file, Stet corrects the links to the file.
- **Replacement in a folder:** Stet shows each changed line before a replacement in all documents. One command restores the files.
- **Export:** Stet prints a document, and writes HTML and PDF files. The files contain the images of your Mac.
- **Encodings:** Stet opens and saves files in UTF-8, UTF-16, Shift_JIS, and EUC-JP.
- **Ordinary files:** Stet works with your folders and your Markdown files, and adds no files to the folders.
- **No network access:** Your text stays on your Mac. The section [Privacy](#privacy) gives the details.

Proofreaders write "stet", which means "let it stand", next to a correction that they withdraw.
In the app, **Stet** is the command that keeps your text as it is.

## Install

| Requirement | Value |
| --- | --- |
| Mac | Apple silicon. Stet does not support an Intel processor. |
| macOS | 14 or later. Development and tests use macOS 26, and earlier versions are untested. |

### Install with Homebrew

1. Run the command:

   ```sh
   brew install --cask seijikohara/tap/stet
   ```

2. [Approve the app](#approve-the-app).

| Task | Command |
| --- | --- |
| Update the app | `brew upgrade --cask stet` |
| Remove the app | `brew uninstall --cask stet` |
| Remove the app, your settings, your drafts, and the list of the places that you kept | `brew uninstall --zap --cask stet` |
| Install the nightly build | `brew install --cask seijikohara/tap/stet@nightly` |
| Update the nightly build | `brew upgrade --cask stet@nightly` |

- **Release:** The cask contains a new release within one day.
- **Nightly build:** The build contains the latest commit of the `develop` branch. `brew upgrade` skips the build unless you name the cask, because the build has no version.
- **One cask:** You can install only one of the two casks at the same time.

### Install without Homebrew

1. Download a build:

   | Build | Content | Download |
   | --- | --- | --- |
   | Release | The latest release, from the `main` branch | [`Stet-arm64.zip`](https://github.com/seijikohara/stet/releases/latest/download/Stet-arm64.zip) |
   | Nightly | The latest commit of the `develop` branch | [`Stet-nightly-arm64.zip`](https://github.com/seijikohara/stet/releases/download/nightly/Stet-nightly-arm64.zip) |

2. Open the archive.
3. Move **Stet** to the **Applications** folder.
4. [Approve the app](#approve-the-app).

> [!NOTE]
> Stet does not update itself. To update the app, repeat the steps.

### Approve the app

macOS blocks the first start of Stet, because Apple has not notarized the app.

- **Reason:** The notarization needs a paid Apple Developer account, which the project does not have.
- **Repetition:** macOS asks again after each update, because macOS cannot recognize two builds as the same app.

> [!IMPORTANT]
> Approve the app only if you trust the repository.

1. Open **Stet**. macOS shows a warning.
2. In the warning, select **Done**, not **Move to Trash**.
3. Open **System Settings** > **Privacy & Security**.
4. Under **Security**, select **Open Anyway** next to the message about Stet. The button disappears about one hour after step 1.
5. Enter your login password.

Apple describes the steps in [Safely open apps on your Mac](https://support.apple.com/en-us/102445).

### Verify the download

GitHub signs a record of the origin of each build.
Before you open the archive, run the command to make sure that the repository produced your download:

```sh
gh attestation verify Stet-arm64.zip --repo seijikohara/stet
```

- **Nightly build:** Use the name of the nightly archive, `Stet-nightly-arm64.zip`.
- **Error:** If the command reports an error, delete the archive, and download the archive again.

## First steps

To start, drop a folder or a Markdown file on the window of Stet.

| Goal | Action |
| --- | --- |
| Open a folder | Press <kbd>⌥⌘O</kbd>. |
| Open a document by its name | Press <kbd>⌘P</kbd>, and type a part of the name. |
| See the next finding of the review | Press <kbd>⌘;</kbd>. |
| Accept the suggestion | Press <kbd>⌘Return</kbd>. |
| Keep your text | Press <kbd>⌥⌘Return</kbd>. |
| Hide the marks of the review | Press <kbd>⇧⌘R</kbd>. |
| Find the broken links of the folder | Press <kbd>⌘3</kbd>. |
| Search in all documents | Press <kbd>⇧⌘F</kbd>. |
| Fade everything except the current paragraph | Press <kbd>⇧⌘D</kbd>. |
| Find a command | Press <kbd>⌘K</kbd>. |

> [!NOTE]
> Stet saves a document one second after your last change. You can turn off the automatic save in the settings.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/links-dark.png">
  <img src="docs/images/links-light.png" alt="A document between two lists. The left list shows three broken links of the folder. The right list shows five links to the document and one link in the document.">
</picture>

The [user guide](docs/guide.md) explains the editor, all rules of the review, the settings, and all keyboard shortcuts.

## Privacy

Stet does not use the network. The app has no account, no telemetry, and no search for updates.

- **Review:** The review runs on your Mac with fixed rules.
- **Spelling:** The spelling check uses the dictionaries of macOS.
- **Links:** If you open an external link, Stet passes the address to your web browser or to another app.
- **Images:** Stet shows only image files on your Mac. For an image on the Internet, Stet shows the address as text.

> [!WARNING]
> An exported web page can contain the address of an image on the Internet. The browser of the reader then loads the image.

Stet stores its data in three places:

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
| CPU time in 10 min without use | 0.01 s |
| Size of the app | 25 MB |

<details>
<summary>Conditions of the measurement</summary>

- **Build:** A release build on December 31, 2026
- **Mac:** Apple M2 Pro with 32 GB of memory and macOS 26.7.5
- **Typed character:** The time ends when the frame is ready for the GPU. The time does not include the work of the GPU.
- **Index:** The 5,000 files contain about 50 MB of text.
- **Memory:** The physical footprint that the command `footprint` reports
- **Open folder:** A folder with 100 files, and one open document. The display slept during the measurement.

</details>

## Limits

### Review and spelling

- **Review:** The review compares your text with fixed rules, and does not check the grammar. The review can therefore miss a problem or mark a correct sentence.
- **Spelling:** The [spelling check](docs/guide.md#check-the-spelling) is off by default, because the dictionaries of macOS contain few technical terms. The check skips Japanese paragraphs.

### Folders and links

- **Undo in a folder:** You can undo only the last replacement in the folder or the last rename. Stet keeps the earlier texts only in memory, and deletes the texts when you quit or open another folder.
- **Links in HTML:** A rename corrects only `<a href>` and `<img src>`. The list of broken links does not contain links in HTML.
- **Uncertain encoding:** The search, a replacement, and the correction of links leave out a document with an uncertain encoding. Another encoding would damage the text, so you first select the correct one.
- **Memory:** Stet keeps the text of the open folder in memory for the search and the links.

### Files

- **Changes by other apps:** Stet merges the changes line by line. If you and another app change the same line, you select a version.
- **Hard links:** Other hard links to a file keep the old text, because a save replaces the complete file. Symbolic links continue to work.
- **Encodings:** Stet opens files in UTF-8, UTF-16 with a byte order mark, Shift_JIS, and EUC-JP. Stet opens no other [encodings](docs/guide.md#encodings).
- **Images in print:** Printed pages and PDF files do not contain images from the Internet, because Stet does not use the network.
- **Paper of a PDF file:** A PDF file has the default paper size of macOS, because the export shows no print dialog.

### Editor

- **Callouts:** All callouts with a name that GitHub does not know have the same color. The signs `+` and `-` of Obsidian do not fold a callout.
- **Writing direction:** Stet does not support languages that people write from right to left.
- **Long paragraphs:** The editor becomes slow in a paragraph of about 100 KB without a line break.
- **Screen readers:** VoiceOver reads the Markdown source. Above 128 KB, VoiceOver reaches only the text around the insertion point, because a larger part would delay your typing.
- **Window:** Stet has one window with one folder. Several documents can be open at the same time.
- **Language of the app:** The app is available only in English.
- **Not included:** Stet has no formulas, no Mermaid diagrams, no plugins, and no synchronization.

## Prior art

| Project | Idea |
| --- | --- |
| [Typora](https://typora.io) | One view that shows the finished document while you write |
| [Obsidian](https://obsidian.md) | A folder of Markdown files with `[[links]]`, and links that follow a renamed file |

Stet is an independent project and contains no code from the listed products.

## License

- **Stet:** [MIT license](LICENSE)
- **Dependencies:** The app contains the licenses in `Contents/Resources/ThirdPartyLicenses.txt`.
