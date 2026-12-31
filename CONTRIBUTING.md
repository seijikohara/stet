# Contribute to Stet

The document is for Rust developers who want to change Stet.

- **Language:** Stet is a native macOS app, written in Rust.
- **User interface:** [GPUI](https://gpui.rs) draws the window on the GPU. The controls come from [GPUI Kit](https://gpui-kit.com).
- **Data:** The app keeps the settings as JSON in the user defaults of macOS. The drafts and the kept places are files in `~/Library/Application Support/Stet`.

## Build from source

You need [rustup](https://rustup.rs) and the Xcode Command Line Tools. `rust-toolchain.toml` selects the Rust version.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --release` |
| Build `target/bundle/Stet.app` | `script/bundle` |
| Run the tests | `cargo test --workspace` |
| Run the linter | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Format the code | `cargo fmt --all` |
| Check the documentation of the code | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` |
| Render the images of the documentation | `cargo run -p stet --example screenshots` |

- **Approval:** A build on your own Mac needs no approval.
- **Missing tools:** If the build fails with `xcrun: error: invalid active developer path`, run `xcode-select --install`.

### Render images

The example `screenshots` draws the window with an invented manual, without a display and without your documents.

| Images | Addition to the command | Folder |
| --- | --- | --- |
| The images of the documentation | None | `docs/images` |
| The images of the documentation, and all other states of the window | `-- --all` | `docs/images` and `target/screenshots` |
| Only some images | A part of their names, such as `-- review` | The folder of each selected image |

### Measure the speed

| Measurement | Command |
| --- | --- |
| One frame in a long document | `cargo run --release -p stet_editor --example measure -- FILE` |
| One keystroke without the window | `cargo run --release -p stet_core --example measure -- FILE` |
| The index and the search of a folder | `cargo run --release -p stet_core --example measure_library` |

The example `measure_library` creates a temporary folder with 5,000 files.

## Source code

The workspace has five crates:

| Crate | Content | Rule |
| --- | --- | --- |
| `crates/stet_core` | Documents, Markdown, edits, folders, and the HTML export | No `unsafe` code, and no dependency on GPUI or on the frameworks of macOS |
| `crates/stet_review` | The rules for English and Japanese text | No `unsafe` code, and no knowledge of Markdown |
| `crates/stet_editor` | The view that shows and edits a document | No `unsafe` code |
| `crates/stet_macos` | The calls to macOS: settings, Finder, file events, spelling, print, window position, and the question before the app quits | All `unsafe` code of the workspace, and no dependency on GPUI |
| `crates/stet` | The app: window, commands, settings, drafts, and the state of the open documents | Calls to macOS only through `stet_macos` or GPUI |

The arrows show the dependencies between the crates:

```mermaid
flowchart TD
    stet["stet: the app"]
    editor["stet_editor: the view of a document"]
    review["stet_review: the rules"]
    macos["stet_macos: the calls to macOS"]
    core["stet_core: documents and folders"]
    stet --> editor
    stet --> review
    stet --> macos
    stet --> core
    editor --> core
```

Each change of the text starts a review and a save:

```mermaid
flowchart TD
    change["The user changes the text"]
    analysis["After 0.4 s, analysis.rs passes the text blocks to stet_review"]
    spelling["If the spelling check is on, spelling.rs asks macOS for unknown words"]
    marks["tab.rs shows the marks in the editor"]
    save["After 1 s, tab.rs starts the save"]
    compare{"Did another app change the file?"}
    replace["contents.rs replaces the file in one step"]
    merge["merge.rs merges both versions"]
    conflict{"Did both sides change the same lines?"}
    decision["The user selects a version"]
    change --> analysis --> marks
    analysis --> spelling --> marks
    change --> save --> compare
    compare -- No --> replace
    compare -- Yes --> merge --> conflict
    conflict -- No --> save
    conflict -- Yes --> decision --> save
```

### Scripts and workflows

| Path | Content |
| --- | --- |
| `script/bundle` | Creates and signs the app bundle |
| `script/third-party-licenses` | Collects the licenses of the dependencies for the app bundle |
| `.github/workflows/ci.yml` | Checks each pull request and each commit on `develop` |
| `.github/workflows/build.yml` | Tests a commit, and builds the app bundle for `nightly.yml` and `release.yml` |
| `.github/workflows/nightly.yml` | Replaces the nightly build |
| `.github/workflows/release.yml` | Publishes a release |

### Modules

The modules in the table contain the most important decisions:

| Module | Content |
| --- | --- |
| `stet_core/src/document` | The text, the undo steps, the merge with another version, and the safe replacement of a file |
| `stet_core/src/document/encoding.rs` | Finds the encoding of a file, replaces similar signs in the typed text, and refuses text that the encoding would change |
| `stet_core/src/document/known.rs` | Connects a known encoding with the bytes of the file. After a change by another app, the encoding decides only about a file without Japanese text, and can add a question |
| `stet_core/src/document/flush.rs` | Waits until a volume has the bytes of a file, also on a network volume that cannot empty the memory of its disk |
| `stet_core/src/document/conflict.rs` | Moves the open conflicts with each change of the text |
| `stet_core/src/markdown` | Divides the text into blocks, and updates only the changed blocks |
| `stet_core/src/editing` | Changes formats, lists, and tables with the smallest edit |
| `stet_core/src/library` | Reads a folder, resolves links, finds broken links, and plans a rename or a replacement |
| `stet_core/src/export` | Writes HTML and plain text |
| `stet_review/src/rule.rs` | Lists the rules with their titles |
| `stet_review/src/english.rs`, `passive.rs` | The rules for English sentences |
| `stet_review/src/dictionary.rs` | Selects the words for the spelling checker of macOS |
| `stet_review/src/japanese.rs`, `style.rs`, `width.rs` | The rules for Japanese sentences |
| `stet_editor/src/block.rs` | Decides which Markdown signs are visible, and places the text |
| `stet_editor/src/flow.rs` | Keeps the positions of the blocks, and draws only the visible blocks |
| `stet_macos/src/print.rs` | Draws an exported page with WebKit, and prints the page or writes a PDF file |
| `stet/src/model/tab.rs` | Saves a document, and reacts to changes by other apps |
| `stet/src/model/saving.rs` | Saves the documents before a command closes, moves, or deletes them |
| `stet/src/model/workspace/changes.rs` | Changes many files, and restores the files in one step |
| `stet/src/model/session.rs` | Finds the documents for the next start, and skips the documents after a crash |
| `stet/src/quit.rs` | Answers macOS before the app quits |
| `stet/src/model/analysis.rs` | Connects the Markdown blocks with the review |
| `stet/src/model/spelling.rs` | Asks macOS only for the paragraphs that changed |
| `stet/src/model/kept.rs` | Remembers the places that the user keeps |
| `stet/src/ui/document.rs` | Shows the tabs of the documents, the text, and the marks in the margin |
| `stet/src/ui/elements.rs` | Combines the controls of GPUI Kit for several parts of the window, and keeps the keyboard in the text after a click on a tab |

### Parts without a control of GPUI Kit

| Module | Reason |
| --- | --- |
| `stet_editor` | The view edits Markdown in its finished form, and marks findings in the text. |
| `stet_editor/src/editor/toolbar.rs` | The commands above a selection have the colors and the font of the document. |
| `stet/src/ui/list.rs` | A list shows the open item and the row of the keyboard at the same time. `List` and `Tree` have one selected row. |
| `stet/src/ui/card.rs` | A card opens with a key next to a line of the text. `HoverCard` and `Popover` open next to a control. |
| `stet/src/ui/state_band.rs` | A band contains buttons. `Alert` contains only text. |
| `stet/src/ui/margin.rs` | The icons of GPUI Kit contain no signs of a proofreader. |

### Rules for a change

- **No other changes in a file:** An edit must never touch text outside its place. Add a test that compares the complete file.
- **No network:** Do not add an HTTP client, and do not load images from an address. A change of the rule also needs a change of the section [Privacy](README.md#privacy).
- **No Markdown in the review:** `stet_review` receives blocks of text and the position of each sign.
- **No calls to the frameworks of macOS outside `stet_macos`:** The other crates use GPUI or the standard library.
- **Few false findings:** A rule must skip the cases that it cannot decide. Add a test for the correct sentences too.
- **A next step in each finding and error:** Describe the cause in plain words, and tell the user what to do.
- **A new rule in all places:** Add the rule to `Rule::ALL`, and describe the rule in the [user guide](docs/guide.md#rules-of-the-review).
- **Invented text in tests and images:** Never add real documents or names to the repository.
- **A reason for each `unsafe` block:** Describe in a `SAFETY` comment why the call is correct.

## Components and dependencies

- **Components:** Build the window with the components of [GPUI Kit](https://gpui-kit.com). Create an own element only if GPUI Kit has no component with the function, and describe the reason in a comment.
- **Versions:** Keep each crate at its latest version. The command `cargo update --dry-run --verbose` lists the crates with a newer version.
- **Older versions:** If another crate needs an older version, write the reason above the entry in `Cargo.toml`.
- **Unused crates:** Remove each crate and each feature that the code does not use.

## Sign the app with your own certificate

By default, `script/bundle` creates an ad hoc signature, so macOS cannot recognize two builds as the same app.
Each build can need the permissions again.

A certificate from your own keychain gives your builds the same identity on your own Mac:

1. Open **Keychain Access**, and select **Keychain Access** > **Certificate Assistant** > **Create a Certificate**.
2. Enter a name, such as `Stet Development`.
3. Select the identity type **Self Signed Root**.
4. Select the certificate type **Code Signing**.
5. Run the script with the name of the certificate:

   ```sh
   CODESIGN_IDENTITY="Stet Development" script/bundle
   ```

> [!CAUTION]
> Never add a certificate or its private key to the repository.

## Branches

| Branch | Content | Effect of each new commit |
| --- | --- | --- |
| `develop` | The latest state. `develop` is the default branch. | A workflow replaces the prerelease `nightly`. |
| `main` | The released state | A workflow publishes a release with a new tag. |

To submit a change:

1. Create a branch from `develop`.
2. Write the commit messages in the format of [Conventional Commits](https://www.conventionalcommits.org).
3. Open a pull request to `develop`.
4. After the check succeeds, merge the pull request with **Squash and merge** or **Rebase and merge**.

## Publish a release

1. Open a pull request from `develop` to `main`:

   ```sh
   gh pr create --base main --head develop --title "Release" --body ""
   ```

2. After the check succeeds, merge the pull request with **Create a merge commit**.

The release workflow then tests the commit, builds the app, and creates the tag and the release.

- **Format of the tag:** `vYYYY.MM.DD-N`, for example `v2026.12.28-1`
- **Date:** The date in Japan at the start of the workflow
- **Number:** `N` counts the releases of the date and starts at 1.

| Situation | Action |
| --- | --- |
| You want to build the same commit again. | Run `gh workflow run release.yml --ref main`. The release gets the next number. |
| You want to update the cask before the daily update of the [Homebrew tap](https://github.com/seijikohara/homebrew-tap). | Run `gh workflow run update.yml --repo seijikohara/homebrew-tap`. |
| The release workflow fails. | Correct the cause, and run the workflow again. A failed workflow publishes no release. |
| The nightly workflow fails. | Correct the cause, and run the workflow again. The previous nightly build stays available. |

## Protected branches and tags

[Rulesets](https://github.com/seijikohara/stet/rules) protect the branches and the release tags.
The rules apply to everyone, including administrators.

| Ruleset | Target | Rules |
| --- | --- | --- |
| `develop` | `develop` | No deletion and no force push. A change needs a pull request, a successful check, and a linear history. |
| `main` | `main` | No deletion and no force push. A change needs a pull request, a successful check, and a merge commit. |
| `release tags` | `v*` | Nobody can move or delete a tag. |

The tag `nightly` has no protection, because each nightly build moves the tag.

## Write the documents

The [document standard](https://github.com/seijikohara/homebrew-tap/blob/main/docs/document-standard.md) applies to all apps of the Homebrew tap.
The most important rules:

- **Sentences:** Write one fact in each sentence, in the active voice, with at most 25 words.
- **Nouns:** Repeat the noun instead of a demonstrative such as `this` or `those`.
- **Facts:** State measured values and conditions. Do not state an opinion or a guess.
- **Form:** Prefer a list or a table to a long explanation.
- **README:** Describe what the app does for its user. Technical elements belong in `CONTRIBUTING.md`.
