# Contribute to Stet

This document is for Rust developers who want to change Stet.

## Build from source

You need [rustup](https://rustup.rs) and the Xcode Command Line Tools.
`rust-toolchain.toml` selects the Rust version.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --release` |
| Build `target/bundle/Stet.app` | `script/bundle` |
| Run the tests | `cargo test --workspace` |
| Run the linter | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Format the code | `cargo fmt --all` |
| Render the images of the documentation | `cargo run -p stet --example screenshots` |

A build on your own Mac needs no approval.
If the build fails with `xcrun: error: invalid active developer path`, run `xcode-select --install`.

### Render images

The example `screenshots` draws the window with an invented manual, without a display and without your documents.
It writes the images of the documentation to `docs/images`.

- To draw all other states of the window too, add `-- --all`. The example writes them to `target/screenshots`.
- To draw only some images, add a part of their names, such as `-- review`.

### Measure the speed

| Measurement | Command |
| --- | --- |
| One frame in a long document | `cargo run --release -p stet_editor --example measure -- FILE` |
| One keystroke without the window | `cargo run --release -p stet_core --example measure -- FILE` |
| The index and the search of a folder | `cargo run --release -p stet_core --example measure_library` |

The last command creates a temporary folder with 5,000 files.

## Source code

| Path | Content |
| --- | --- |
| `crates/stet_core` | Documents, Markdown, edits, folders, and the HTML export. It contains no `unsafe` code, and it does not depend on macOS or GPUI. |
| `crates/stet_review` | The rules for English and Japanese text. It contains no `unsafe` code, and it does not read Markdown. |
| `crates/stet_editor` | The view that shows and edits a document |
| `crates/stet_macos` | The calls to macOS: settings, Finder, file events, spelling, print, window position, and the question before the app quits. All `unsafe` code is in this crate. |
| `crates/stet` | The app: window, commands, settings, drafts, and the state of the open documents |
| `script/bundle` | Creates and signs the app bundle |
| `script/third-party-licenses` | Collects the licenses of the dependencies for the app bundle |
| `.github/workflows/ci.yml` | Checks each pull request and each commit on `develop` |
| `.github/workflows/build.yml` | Tests a commit and builds the app bundle for the next two workflows |
| `.github/workflows/nightly.yml` | Replaces the nightly build |
| `.github/workflows/release.yml` | Publishes a release |

These modules contain the most important decisions:

| Module | Content |
| --- | --- |
| `stet_core/src/document` | The text, the undo steps, the merge with another version, and the safe replacement of a file |
| `stet_core/src/document/encoding.rs` | Finds the encoding of a file, replaces similar signs in new text, and refuses text that the encoding would change |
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
| `stet_editor/src/flow.rs` | Keeps the positions of the blocks, and draws only the visible ones |
| `stet_macos/src/print.rs` | Draws an exported page with WebKit, and prints it or writes a PDF file |
| `stet/src/model/tab.rs` | Saves a document, and reacts to changes by other apps |
| `stet/src/model/saving.rs` | Saves the documents before a command closes, moves, or deletes them |
| `stet/src/model/workspace/changes.rs` | Changes many files, and restores them in one step |
| `stet/src/model/session.rs` | Finds the documents for the next start, and skips them after a crash |
| `stet/src/quit.rs` | Answers macOS before the app quits |
| `stet/src/model/analysis.rs` | Connects the Markdown blocks with the review |
| `stet/src/model/spelling.rs` | Asks macOS only for the paragraphs that changed |
| `stet/src/model/kept.rs` | Remembers the places that the user keeps |

### Rules for a change

- **No other changes in a file:** An edit must never touch text outside its place. Add a test that compares the complete file.
- **No network:** Do not add an HTTP client, and do not load images from an address. If this changes, change the section Privacy in the README.
- **No Markdown in the review:** `stet_review` receives blocks of text and the position of each sign.
- **No macOS calls outside `stet_macos`:** The other crates use GPUI or the standard library.
- **Few false findings:** A rule must skip the cases that it cannot decide. Add a test for the correct sentences too.
- **A next step in each finding and error:** Describe the cause in plain words, and tell the user what to do.
- **A new rule in all places:** Add it to `Rule::ALL`, and describe it in the [user guide](docs/guide.md#rules-of-the-review).
- **Invented text in tests and images:** Never add real documents or names to the repository.
- **A reason for each `unsafe` block:** Describe in a `SAFETY` comment why the call is correct.

## Sign the app with your own certificate

`script/bundle` creates an ad hoc signature by default.
macOS then cannot recognize a new build as the same app, so each build can need the permissions again.
A certificate from your own keychain solves this problem on your own Mac:

1. Open **Keychain Access**, and select **Keychain Access** > **Certificate Assistant** > **Create a Certificate**.
2. Enter a name, such as `Stet Development`.
3. Select the identity type **Self Signed Root** and the certificate type **Code Signing**.
4. Run the script with the name of the certificate:

   ```sh
   CODESIGN_IDENTITY="Stet Development" script/bundle
   ```

Never add a certificate or its private key to the repository.

## Branches

| Branch | Content | A new commit publishes |
| --- | --- | --- |
| `develop` | The latest state. This is the default branch. | The prerelease `nightly`, which replaces the previous one |
| `main` | The released state | A release with a new tag |

To submit a change:

1. Create a branch from `develop`.
2. Use [Conventional Commits](https://www.conventionalcommits.org) for the commit messages.
3. Open a pull request to `develop`.
4. Merge the pull request with **Squash and merge** or **Rebase and merge** after the check succeeds.

## Publish a release

1. Open a pull request from `develop` to `main`:

   ```sh
   gh pr create --base main --head develop --title "Release" --body ""
   ```

2. Merge the pull request with **Create a merge commit** after the check succeeds.

The release workflow then tests the commit, builds the app, and creates the tag and the release.
The tag has the format `vYYYY.MM.DD-N`, for example `v2026.12.28-1`.
The date is the date in Japan. `N` counts the releases of that day and starts at 1.

To build the same commit again, run `gh workflow run release.yml --ref main`.
The new release gets the next number.

The [Homebrew tap](https://github.com/seijikohara/homebrew-tap) looks for a new release once a day.
To update the cask immediately, run `gh workflow run update.yml --repo seijikohara/homebrew-tap`.

If the release workflow fails, no release appears. Correct the cause, and run the workflow again.
If the nightly workflow fails, the previous nightly build stays available.

## Protected branches and tags

[Rulesets](https://github.com/seijikohara/stet/rules) protect the branches and the release tags.
They apply to everyone, including administrators.

| Ruleset | Target | Rules |
| --- | --- | --- |
| `develop` | `develop` | No deletion and no force push. Changes need a pull request, a successful check, and a linear history. |
| `main` | `main` | No deletion and no force push. Changes need a pull request, a successful check, and a merge commit. |
| `release tags` | `v*` | A tag cannot move, and nobody can delete it. |

The tag `nightly` has no protection, because it moves with each nightly build.
