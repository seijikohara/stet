# Use Stet

This guide is for people who installed Stet.
For the installation, read the [README](../README.md#install).

- [Open documents](#open-documents)
- [Write](#write)
- [Work with a folder](#work-with-a-folder)
- [Review your text](#review-your-text)
- [Rules of the review](#rules-of-the-review)
- [Focus on one paragraph](#focus-on-one-paragraph)
- [Export and copy](#export-and-copy)
- [Save, drafts, and changes by other apps](#save-drafts-and-changes-by-other-apps)
- [Change the settings](#change-the-settings)
- [Supported Markdown](#supported-markdown)
- [What Stet stores](#what-stet-stores)
- [Solve a problem](#solve-a-problem)
- [Keyboard shortcuts](#keyboard-shortcuts)

## Open documents

| Goal | Action |
| --- | --- |
| Open a folder | Press <kbd>⌥⌘O</kbd>, or drop the folder on the window |
| Open a file | Press <kbd>⌘O</kbd>, or drop the file on the window |
| Create a document | Press <kbd>⌘N</kbd> |
| Open a document of the folder by its name | Press <kbd>⌘P</kbd>, and type a part of the name |
| Go to a heading of the document | Press <kbd>⇧⌘O</kbd>, and type a part of the heading |
| Switch to a folder that you used before | Click the name of the folder at the top of the sidebar |

Stet has one window with one folder. It shows tabs when two or more documents are open.
At the next start, Stet opens the last folder and its documents again.
If they ended the last start, Stet [starts without them](#solve-a-problem).

If you close the window with <kbd>⇧⌘W</kbd>, the app quits.

The bottom of the window shows the length of the text, the reading time, and the position of the insertion point.
For a text that is mostly Japanese, it shows characters instead of words.

## Write

Stet shows the finished document, and you write directly in it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/write-dark.png">
  <img src="images/write-light.png" alt="A document with headings, a code block, and a callout. The files are on the left, and the findings are on the right.">
</picture>

### See the Markdown signs

The signs, such as `**` and `##`, appear only on the line with the insertion point.
If you select text, they appear on all selected lines. The other lines show their finished form.

| Part | With the insertion point inside |
| --- | --- |
| Paragraph, heading, or list item | The signs of the current line are visible. |
| Table | The table shows its source, with straight columns. |
| Code block | The first and the last line with the fences are visible. |
| Front matter | The settings at the start of the file are visible. |
| HTML | Stet always shows the source. |

Front matter is closed at first. Click **Front matter** to open or close it.

### Format text

Select text with the pointer, and a small toolbar appears.
You can also use the menu **Format** or these shortcuts:

| Format | Shortcut |
| --- | --- |
| Bold, italic, strikethrough | <kbd>⌘B</kbd>, <kbd>⌘I</kbd>, <kbd>⇧⌘X</kbd> |
| Code | <kbd>⌘E</kbd> |
| Link | <kbd>⇧⌘K</kbd> |
| Heading 1 to 6 | <kbd>⌃1</kbd> to <kbd>⌃6</kbd> |
| Body text | <kbd>⌃0</kbd> |
| Task | <kbd>⌘L</kbd> |

- Without a selection, a format applies to the word at the insertion point.
- Use the same shortcut again to remove the format.
- To create a link, select text and paste an address that starts with `https://`, `http://`, or `mailto:`.

### Write lists and tasks

- Press <kbd>Return</kbd> to start the next item. In an empty item, <kbd>Return</kbd> ends the list.
- Press <kbd>Tab</kbd> or <kbd>⇧Tab</kbd> to change the level of an item.
- Press <kbd>⇧Return</kbd> to start a new line without a new item.
- Press <kbd>⌫</kbd> at the start of an item to remove its sign.
- Click a checkbox to complete a task.

If you add an item to a numbered list, Stet corrects only the numbers that follow it. It keeps the signs of your lists.

### Write tables

Click a table to edit it:

| Goal | Shortcut |
| --- | --- |
| Go to the next or the previous cell | <kbd>Tab</kbd>, <kbd>⇧Tab</kbd> |
| Add a row below | <kbd>Return</kbd> or <kbd>⌃⌘↓</kbd> |
| Add a row above | <kbd>⌃⌘↑</kbd> |
| Add a column before or after | <kbd>⌃⌘←</kbd>, <kbd>⌃⌘→</kbd> |
| Delete the row, or all rows that the selection touches | <kbd>⌃⌘⌫</kbd> |
| Delete the column at the insertion point | <kbd>⌃⇧⌘⌫</kbd> |

**Format** > **Align Table Columns** adds spaces to the source, so that its columns are straight in every editor.
It counts a Japanese character as two Latin letters. Stet never aligns a table without this command.

A table needs a header and one column. The commands do not delete the header row or the only column.
If a row has more cells than the header, the extra cells have no column. **Delete Column** does nothing in an extra cell.

### Add images and code

Stet shows an image with its text as the caption, for example `![The queue](images/queue.png)`.
The path starts at the folder of the document.

- Stet shows only image files on your Mac. For an image on the Internet, it shows the address.
- Save a new document before you add an image with a relative path.
- If another app changes an image, Stet can show the old image until its next start.

Stet colors code blocks in about 25 languages, such as Rust, TypeScript, Python, SQL, and YAML.
Write the language after the opening fence.
Scroll sideways to read a wide table or a long line of code.

### Open a link

Hold <kbd>⌘</kbd>, and click the link:

| Target | Result |
| --- | --- |
| A Markdown file | The document opens in Stet. |
| A heading | Stet scrolls to the heading. |
| Another file or a folder | The Finder shows it. |
| An address that starts with `https:`, `http:`, `mailto:`, or `tel:` | Your web browser or another app opens it. |
| Another address, such as `file:///…` | Stet does not open it, because it can start an app. |

### Find text in the document

1. Press <kbd>⌘F</kbd>, and type the text.
2. Press <kbd>⌘G</kbd> for the next result, or <kbd>⇧⌘G</kbd> for the previous one.
3. Press <kbd>Esc</kbd> to close the search.

The three buttons in the search field match the case, match complete words, or use a regular expression.

### Replace text in the document

1. Press <kbd>⌥⌘F</kbd>, and type the text to find.
2. Press <kbd>⌥⌘F</kbd> again to move to the second field, and type the new text.
3. Press <kbd>Return</kbd> to replace the current result and to go to the next one.

To replace all results in one step, click **Replace all**. Stet then shows the number of replacements.
Press <kbd>⌘Z</kbd> to restore the text. If the second field is empty, Stet removes the results.

If you search with a regular expression, the new text can use its groups:

| Text | Meaning |
| --- | --- |
| `$1`, `$2` | The text of the first or the second group |
| `${name}` | The text of the group `(?<name>…)` |
| `$$` | A dollar sign |

For example, search for `(\d+)/(\d+)`, and replace it with `$2/$1`. Stet then changes `12/2026` to `2026/12`.

To change all documents of the folder, [replace text in the folder](#replace-text-in-the-folder).

## Work with a folder

Stet works with ordinary folders, and it adds no files to them.
The sidebar has three pages: **Files**, **Search**, and **Problems**.

### See the files

The page **Files** lists Markdown files (`.md`, `.markdown`, `.mdx`) and images.

- Stet leaves out hidden files and the files that `.gitignore` or `.ignore` excludes.
- It leaves out folders without documents and images, and it does not follow links to other folders.
- If you click an image, the Finder shows it.

Control-click a file or a folder to use these commands:

| Command | Effect |
| --- | --- |
| **New Document Here** | Creates a document in this folder |
| **Rename…** | [Changes the name](#rename-a-file) and the links to the file |
| **Show in Finder** | Opens a Finder window with the file |
| **Move to Trash** | Saves your changes, and moves the file to the Trash immediately. Stet does not ask first. |

### Search the folder

1. Press <kbd>⇧⌘F</kbd>, and type the text.
2. Click a result to open the document at this line.

Stet lists the first 1,000 lines. It searches the saved files, so it does not find unsaved changes.

If the [encoding](#encodings) of a document is uncertain, Stet does not search the document. A line above the results shows the number of the omitted documents.
To include them, click the line, open each document from the page **Problems**, and select its encoding.

### Replace text in the folder

1. [Search the folder](#search-the-folder), and click **Replace…** above the results.
2. Type the new text. The dialog lists each document with its lines after the change.
3. To keep the text of a document, clear its checkbox.
4. Click **Replace**, or press <kbd>Return</kbd> in the field.

- **Undo:** To restore all files, click **Undo** in the message, or select **Edit** > **Undo Changes of Files**.
- **Limit of the undo:** Stet can undo only the last replacement in the folder or the last rename, until Stet quits or opens another folder. A replacement that changes no document keeps the undo of the command before it.
- **All matches:** Stet replaces all matches in the selected documents, also after the first 1,000 lines.
- **Later changes:** If a file changed after the search, Stet keeps the file and names it in the message. The undo follows the same rule.
- **Repeated undo:** If the undo does not restore a document, correct the problem, and select **Undo Changes of Files** again. The second undo changes only the remaining documents.
- **Unclear encoding:** Stet does not change a file that can have several [encodings](#encodings), and it names the file in the message. To include the file, open it, and select its encoding.
- **Unsaved changes:** In an open document with unsaved changes, Stet changes only the text in the editor. The next save writes the file.
- **Empty field:** If the field is empty, click **Replace** to remove the matches. <kbd>Return</kbd> then has no effect.
- **Regular expressions:** The new text can use [groups](#replace-text-in-the-document).

### Write links between documents

| Link | Target |
| --- | --- |
| `[Setup](guide/setup.md)` | A file, relative to the document |
| `[Setup](/guide/setup.md)` | A file, relative to the open folder or to the root of its Git repository |
| `[Limits](setup.md#time-limits)` | A heading, with the name that GitHub gives to it |
| `[[setup]]` | The nearest file with this name |
| `[[setup#Time limits]]` | A heading of this file |
| `[[setup\|How to start]]` | The same file, with another text |

Press <kbd>⌘5</kbd> to see the page **Links**.
It lists the links to the document and the links in the document. Click a link to see its place in the text.

### Find broken links

Press <kbd>⌘3</kbd> to see the page **Problems**:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/links-dark.png">
  <img src="images/links-light.png" alt="The page Problems with three broken links, and the page Links of a document">
</picture>

| Message | Solution |
| --- | --- |
| **Add a target** | The link is empty. Write a path or an address. |
| **No file has this path** | Correct the path. If a file has a similar name, Stet suggests it. |
| **No heading has this name** | Correct the part after `#`. |
| **The case of the letters differs** | Correct the letters. Such a link can fail on another computer. |

Stet does not check addresses on the Internet.
It also skips paths that start with `/` and have no file, because a website can define them.

### Rename a file

1. Open the document, and select **File** > **Rename…**.
2. Type the new name. You can omit the extension. The dialog lists each document with a link to the file.
3. Click **Rename**.

Stet first saves the open documents of the folder, also if you turned off **Save automatically**.
It then renames the file and corrects the links in the listed documents.
It writes the changed documents immediately.

- The command also works for folders in the sidebar, but it cannot move a file to another folder.
- **Undo:** To restore the name and all links, click **Undo** in the message, or select **Edit** > **Undo Changes of Files**.
- **Unclear encoding:** Stet does not correct the links in a document that can have several [encodings](#encodings). The dialog and the message name the document. To include the document, open it, and select its encoding before the rename.
- **Later changes:** If a document with a corrected link changed after the rename, the undo changes nothing and names the document.
- **Later links:** The undo does not correct links that you wrote after the rename.
- **Files that Stet cannot write:** If a document with a link is read-only or locked, Stet changes nothing and names the document. The undo follows the same rule.
- **Stopped undo:** If the undo cannot write a document after it started, it keeps the remaining changes. Correct the problem, and select **Undo Changes of Files** again.
- **HTML:** Stet corrects `<a href>` and `<img src>`. It does not correct other attributes, such as `srcset`.
- If Stet cannot save an open document of the folder, it does not rename the file.
- If another app changed a listed document in the meantime, Stet stops before the first change.

## Review your text

Stet reviews the text about half a second after you stop typing.
It draws a mark in the margin and a line below the words.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/review-dark.png">
  <img src="images/review-light.png" alt="A document with marks in the margin, and the card of a finding with the buttons Apply and Stet">
</picture>

| Mark | Kind | Meaning |
| --- | --- | --- |
| A line with a loop | **Delete** | Remove the words. |
| A bar and a wave | **Replace** | Write the suggested words instead. |
| A line with a step | **Split** | Divide the sentence. |
| A question mark in a circle | **Check** | Read the advice, and write the text again. |

1. Press <kbd>⌘;</kbd> to see the next finding, or click a mark. A card explains the problem.
2. Press <kbd>⌘Return</kbd> to apply the suggestion, or change the text yourself.
3. To keep your text, press <kbd>⌥⌘Return</kbd>. This is the command **Stet**.

If the card has several suggestions, click one of them.
Without a suggestion, the card has no button **Apply**.

Stet remembers the places that you keep, and it does not mark them again while the sentence stays the same.
To see them, press <kbd>⌘6</kbd> and select **Kept**. **Review again** restores a mark.

To hide all marks, click **Review** in the title bar, or press <kbd>⇧⌘R</kbd>.

### What the review reads

- The review reads paragraphs, headings, lists, tables, and callouts.
- It skips code, addresses, front matter, and quotations.
- It treats a paragraph with kana as Japanese, and all other paragraphs as English.

The review compares your text with fixed rules and word lists.
It does not check the grammar, so read the text yourself too.

### Check the spelling

The spelling check is off at first, because the dictionaries of macOS contain few technical terms.

1. Press <kbd>⌘,</kbd>, and select **Review**.
2. Under **Spelling**, turn on **Check the spelling**.

Stet marks each word that macOS does not know. Click a suggestion in the card to replace the word.

- **Suggestions:** macOS supplies up to five suggestions for a word. Stet asks for them when the card opens.
- **Languages:** macOS recognizes the language of each sentence. To select one language, open **System Settings** > **Keyboard**, click **Edit** next to the input sources, and change **Spelling**.
- **Skipped text:** The check skips Japanese paragraphs, code, addresses, front matter, and quotations.
- **Names:** The check skips words with a digit, an underscore, or a capital letter after the first letter. It also skips capitalized words inside a sentence, except in German.
- **Your terms:** To accept a word in all documents, add the word to the [glossary](#use-your-own-words), and write it into both fields.

Stet never adds a word to the dictionary of macOS. The words that you taught macOS in other apps are correct in Stet too.

## Rules of the review

You can turn off each rule in the settings.

### Rules for both languages

| Rule | Example | Fix |
| --- | --- | --- |
| **Long sentences** | More than 25 English words, or more than 60 Japanese characters | Split the sentence, or make a list. |
| **Vague words** | `simply`, `easily`, `etc.`, `適切に`, `など` | Remove the word, or state the fact. |
| **Wordy phrases** | `in order to`, `utilize`, `することができる` | Write `to`, `use`, `できる`. |
| **Double negatives** | `not uncommon`, `ないわけではない` | Write the positive form, such as `common`. |
| **Link texts** | `[click here](setup.md)`, `[こちら](setup.md)` | Use the title of the target. |
| **Heading levels** | A heading of level 4 directly after level 2 | Use level 3. |
| **Inconsistent terms** | `email` and `e-mail` in one document | Use the more frequent spelling. |
| **Glossary** | A word from your own list | Use the word that you defined. |

### Rules for English

| Rule | Example | Fix |
| --- | --- | --- |
| **Passive voice** | `The file is parsed by the server.` | Name who acts: `The server parses the file.` |
| **“Please” in instructions** | `Please click the button.` | Write `Click the button.` |
| **Nouns as verbs** | `You can login.` | Write `log in`. |

The rule **Passive voice** accepts words that describe a state, such as `is installed`.
The rule for `please` accepts a request for a favor, such as `Please report the problem`.

### Rules for Japanese

| Rule | Example | Fix |
| --- | --- | --- |
| **Many commas** | Four or more commas between the parts of a sentence | End the sentence earlier, or make a list. |
| **Speculation** | `と思います`, `かもしれません` | State the fact or the condition. |
| **Repeated particles** | `ファイルを設定を` | Use another particle, or add the verb. |
| **Long vowel marks** | `サーバ` and `サーバー` in one document | Use one spelling. |
| **Polite and plain style** | `です` and `である` in one document | Use the more frequent style. |
| **Full-width and half-width characters** | `１` and `1` in one document | Use one form. |

### Use your own words

1. Press <kbd>⌘,</kbd>, and select **Review**.
2. Under **Glossary**, type a word into **Word to avoid** and a better word into **Word to write**.
3. Click **Add**.

If you leave **Word to write** empty, Stet marks the word without a suggestion.
If both fields contain the same word, the [spelling check](#check-the-spelling) accepts the word.

## Focus on one paragraph

Press <kbd>⇧⌘D</kbd> to turn the focus mode on or off.
It hides the sidebar and the panel, and it fades all paragraphs except the current one.
The current line stays in the middle of the window.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/focus-dark.png">
  <img src="images/focus-light.png" alt="A document in the focus mode. Only the paragraph with the insertion point has its full color.">
</picture>

## Export and copy

| Goal | Action |
| --- | --- |
| Create a web page | Press <kbd>⇧⌘E</kbd> |
| Create a PDF file | Select **File** > **Export as PDF…** |
| Print | Press <kbd>⌥⌘P</kbd> |
| Copy for an email or another editor | Press <kbd>⌥⌘C</kbd> |
| Copy without Markdown signs | Select **File** > **Copy as Plain Text** |

The two copy commands use the selection. Without a selection, they use the complete document.
The usual shortcut <kbd>⌘C</kbd> copies the Markdown source, and other apps can also paste it with its format.

An exported page is one HTML file with a table of contents. It adapts to a light or dark appearance.

- The file contains the images of your Mac. Images on the Internet stay links, and the message after the export states their number.
- The page contains no front matter, no comments, and no scripts. It shows other HTML as text.
- Links such as `[[setup]]` become text if they point to another file.

Printed pages and PDF files have the same content as an exported page, with some differences:

- **Images on the Internet:** The pages show the text of the image instead. Stet makes no request for them.
- **Colors:** The pages always have the colors of a light appearance.
- **Long lines:** Code and wide tables break into several lines, because paper does not scroll.
- **Paper:** The print dialog of macOS contains the paper size. A PDF file has the default paper size and the default margins of macOS.

## Save, drafts, and changes by other apps

### Save

Stet saves a document one second after your last change.
The new file differs from the old one only in the places that you edited. The line breaks and the spaces in other places stay the same.
A file can mix LF and CRLF line breaks. A new line then has the same line break as the line at the insertion point.

If you turned off **Save automatically**, press <kbd>⌘S</kbd>. The title bar shows **Edited** until you save.

A save keeps the permissions of the file and follows symbolic links.
It replaces the file, so another hard link to the file keeps the old text.

### Encodings

Stet finds the encoding of a file, and it keeps the encoding when it saves. The bar below the document shows the name of the encoding.

| Encoding | Condition |
| --- | --- |
| UTF-8 | With or without a byte order mark. New documents use UTF-8 without the mark. |
| UTF-16 LE, UTF-16 BE | The file starts with a byte order mark. |
| Shift_JIS, EUC-JP | The bytes stay the same when Stet writes the unchanged text again. |

- **Unclear encoding:** If the bytes do not decide the encoding, Stet shows the text in each possible encoding, with the more likely one first. Click **Open as …** next to the correct text.
- **Short Japanese text:** The bytes of a few words in Shift_JIS or EUC-JP can also be valid in UTF-8. Stet asks for the encoding if the text in UTF-8 has rare letters, such as `店名` with the bytes of `Ź̾`.
- **One or two characters:** Stet opens some short texts as UTF-8 without a question, because the bytes are letters of European languages. In EUC-JP, `他` has the bytes of `¾`. In Shift_JIS, `ﾅｼ` has the bytes of `ż`.
- **Rare letters in UTF-8:** Stet can ask the same question about a file in UTF-8, such as a short text with `ș`. Click **Open as UTF-8**.
- **Folder:** The folder search, a replacement in the folder, and the correction of links include an uncertain file only after you select its encoding.
- **Selected encoding:** Stet remembers the encoding of the last 500 files for which you selected one, or which you converted to UTF-8. If the file does not have the selected encoding any more, Stet finds the encoding again.
- **Wrong selection:** To correct a selection, close the document, and open it again. Stet asks again while the encoding is unclear.
- **Similar signs:** Shift_JIS and EUC-JP have only one form of some signs. In a document with one of the two encodings, Stet replaces `〜`, `—`, `‖`, `−`, `¢`, `£`, and `¬` with `～`, `―`, `∥`, `－`, `￠`, `￡`, and `￢` when you type, paste, or replace text.
- **Search for similar signs:** Each search uses the form of the document. A search for `〜` finds `～` in a document in Shift_JIS or EUC-JP, but not in a document in UTF-8.
- **Links with similar signs:** A link to a file with one of the signs in its name needs UTF-8. Stet does not rename a file if a link in Shift_JIS or EUC-JP cannot contain the new name.
- **Missing character:** Shift_JIS and EUC-JP do not have all characters, such as emoji. Stet then does not save the document, and a message names the first missing character. Click **Convert to UTF-8**, or remove the character.
- **Conversion:** To convert a document at any time, select **File** > **Convert to UTF-8**. The line breaks stay the same. You cannot undo the conversion.

### Drafts

A new document is a draft without a file. The title bar shows **Draft**.
Stet stores drafts by itself, and it opens all of them again at the next start.

To choose a name and a folder, press <kbd>⌘S</kbd>.
If you close a draft with text, Stet asks what to do. **Don’t save** deletes the text.
Stet deletes the draft only after the new file is complete.

### Changes by other apps

If another app changes an open file, Stet adds the changes to your text.
It compares the lines of both versions.
If the other app converted the line breaks of the whole file, Stet keeps the new line breaks, also after an undo.

If both sides changed the same lines, Stet shows both versions above the document:

1. Compare **Your version** with **The version in the file**.
2. Click **Use this version** below the correct one.

Your selection changes only these lines. The other lines stay as they are, also if you or the other app changed them later.
If the other app changes the same lines again before your selection, Stet shows its latest version.

Stet does not save automatically until you select a version.
If you close the document before that, Stet asks. **Save** replaces the other version with yours, and **Don’t save** keeps the file.

If another app deletes the file, click **Create again** or **Save as…**.

### Quit

Stet saves all documents before it quits, and it waits for the end of the last save.
If you open or change a document during that time, Stet saves that document too.
Stet asks only about the documents that it cannot save by itself:

- You turned off **Save automatically**, and the document has changes.
- Another app changed the same lines, or it deleted the file.
- The last save failed.

**Don’t save** has an effect only on these documents. Stet still saves the other ones.
If a save fails, Stet does not quit, and it shows the document with the problem.

If you quit during a [replacement in the folder](#replace-text-in-the-folder) or its undo, Stet stops after the current document.
The other documents keep their text. You cannot undo the finished part after the quit.
If you quit after you click **Rename** or restore a name, Stet first saves the open documents and changes all links.
If the rename fails, Stet does not quit, and it shows the error. To restore the changed files, correct the problem, and select **Edit** > **Undo Changes of Files**.

Stet does the same if you select **Quit** in the Dock, or if you log out, restart, or shut down the Mac.
If Stet has to ask, macOS stops the logout.
Answer the question, and then log out again.
macOS also stops the logout if the last save, a rename, or the current document of a replacement takes more than 2 seconds, for example on a slow network folder.
Stet then quits after the end of the work, and you can log out again.

## Change the settings

Press <kbd>⌘,</kbd> to open the settings:

| Page | Setting | Default | Effect |
| --- | --- | --- | --- |
| **Editor** | **Text size** | 16 | Changes the size of the text, from 13 to 25 |
| **Editor** | **Text width** | **Medium** | Sets the length of a line to 60 (**Narrow**), 72, or 88 (**Wide**) characters |
| **Editor** | **Line spacing** | **Regular** | Changes the distance between the lines |
| **Editor** | **Save automatically** | On | Saves one second after your last change |
| **Review** | **English**, **Japanese** | On | Reviews the paragraphs in this language |
| **Review** | **Rules** | All on | Turns each rule on or off |
| **Review** | **Check the spelling** | Off | Marks the words that [macOS does not know](#check-the-spelling) |
| **Review** | **Glossary** | Empty | Contains [your own words](#use-your-own-words) |
| **Review** | **Kept places** | Empty | **Review all again** removes all your decisions |
| **Files** | **Open the last folder at the start** | On | Opens the last folder and its documents |
| **Files** | **Line breaks of new documents** | **LF** | Selects LF or CRLF. Stet keeps the line breaks of an existing file. |

Stet follows the light or dark appearance of macOS.

## Supported Markdown

| Notation | Support |
| --- | --- |
| [CommonMark](https://commonmark.org) | Headings, lists, quotes, code, links, images, and all other parts |
| [GitHub Flavored Markdown](https://github.github.com/gfm/) | Tables, tasks, strikethrough, and web addresses without brackets |
| Footnotes | `[^1]` in the text, and `[^1]: Text` for the footnote |
| Callouts | `> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`, and `> [!CAUTION]` |
| Callouts with other names | `> [!info]`. The name is the title, and all names have the same color. |
| Callouts with a title | `> [!info] Title`. The text replaces the name. |
| Callouts that fold in Obsidian | `> [!info]+` and `> [!info]-`. Stet always shows the content. |
| Links to pages | `[[page]]`, `[[page#Heading]]`, and `[[page\|Text]]` |
| Front matter | YAML between two lines with `---` at the start of the file |
| HTML | Stet shows the source, and it does not run it. |

Stet shows formulas and Mermaid diagrams as text.
It does not support languages that people write from right to left.

## What Stet stores

| Content | Location |
| --- | --- |
| Drafts | `~/Library/Application Support/Stet/Drafts` |
| The kept places, with the sentence and the path of the file | `~/Library/Application Support/Stet/kept.json` |
| The settings, the last folders and documents, the selected encodings with the path of each file, and the position of the window | `~/Library/Preferences/io.github.seijikohara.stet.plist` |

If Stet cannot read a part of `kept.json`, it uses the rest and keeps the original as `kept-unreadable.json`.

Stet does not use the network. It passes external links to your web browser or your mail app, and it does not load images from the Internet.

macOS asks for your permission before Stet reads files in folders such as **Documents** and **Downloads**.
To change the permission, open **System Settings**, and select **Privacy & Security**.

## Solve a problem

| Problem or message | Solution |
| --- | --- |
| **Stet does not know the encoding of the file** | Convert the file to UTF-8 in another editor, and open it again. |
| **Stet is not sure about the encoding of the file** | Open the file, and [select the correct text](#encodings). The folder search then includes the file. |
| **… has no character …** | Click **Convert to UTF-8**, or remove the character. |
| **Stet cannot save …** | Read the reason in the message. Correct the permissions or free some space, and click **Try again**. |
| **Stet cannot read …** | Correct the permissions of the file, and click **Try again**. To keep the text in another file, click **Save as…**. |
| **The file of this document is gone** | Click **Create again**, or click **Save as…** to use another name. |
| **Another application changed the same text** | [Select a version](#changes-by-other-apps) for each part. |
| **Stet did not open your documents** | The last start ended while Stet opened them. Press <kbd>⌘O</kbd> to open one document, or click **Open again** to try all of them. |
| **… already exists** | Select another name. |
| **The regular expression is not valid** | Correct the expression, or turn off **Use a regular expression**. |
| **Stet does not open this link** | The address can start an app. If you trust it, copy it to the app that opens it. |
| **… is open in another tab** | Close that document, or use another name for **Save as…**. |
| **The link is broken** | Change the link, or create the file. The page **Problems** lists all broken links. |
| A file is not in the list | Look into `.gitignore`. Stet leaves out the files that it excludes. |
| An image does not appear | Read the message in brackets. It names the reason, such as a missing file. |
| **The review is off** | Click **Show the marks**. |
| The review marks a correct sentence | Press <kbd>⌥⌘Return</kbd> to keep the text, or turn off the rule. |
| Typing is slow | Divide very long paragraphs. A paragraph of about 100 KB slows down the editor. |
| A new file does not appear in the sidebar | Press <kbd>⌘R</kbd> to read the folder again. |

If a problem stays, [report it](https://github.com/seijikohara/stet/issues) with the text of the message.

## Keyboard shortcuts

Press <kbd>⌘K</kbd> to search the commands.

### Documents and window

| Action | Shortcut |
| --- | --- |
| New document | <kbd>⌘N</kbd> |
| Open a file, open a folder | <kbd>⌘O</kbd>, <kbd>⌥⌘O</kbd> |
| Go to a document, go to a heading | <kbd>⌘P</kbd>, <kbd>⇧⌘O</kbd> |
| Save, save as | <kbd>⌘S</kbd>, <kbd>⇧⌘S</kbd> |
| Show in Finder | <kbd>⌥⌘R</kbd> |
| Export as HTML, copy as HTML | <kbd>⇧⌘E</kbd>, <kbd>⌥⌘C</kbd> |
| Print | <kbd>⌥⌘P</kbd> |
| Next document, previous document | <kbd>⌃Tab</kbd> or <kbd>⇧⌘]</kbd>, <kbd>⌃⇧Tab</kbd> or <kbd>⇧⌘[</kbd> |
| Close the document | <kbd>⌘W</kbd> |
| Close the window and quit | <kbd>⇧⌘W</kbd> or <kbd>⌘Q</kbd> |
| Minimize the window | <kbd>⌘M</kbd> |
| Hide Stet, or hide the other apps | <kbd>⌘H</kbd>, <kbd>⌥⌘H</kbd> |
| Settings | <kbd>⌘,</kbd> |

### View and search

| Action | Shortcut |
| --- | --- |
| Show **Files**, **Search**, or **Problems** | <kbd>⌘1</kbd>, <kbd>⌘2</kbd> or <kbd>⇧⌘F</kbd>, <kbd>⌘3</kbd> |
| Show **Outline**, **Links**, or **Findings** | <kbd>⌘4</kbd>, <kbd>⌘5</kbd>, <kbd>⌘6</kbd> |
| Show or hide the sidebar, show or hide the panel | <kbd>⌃⌘S</kbd>, <kbd>⌥⌘0</kbd> |
| Focus mode | <kbd>⇧⌘D</kbd> |
| Larger text, smaller text, original size | <kbd>⌘+</kbd>, <kbd>⌘−</kbd>, <kbd>⌘0</kbd> |
| Find in the document | <kbd>⌘F</kbd> |
| Find and replace in the document | <kbd>⌥⌘F</kbd> |
| Replace the current result | <kbd>Return</kbd> in the second field |
| Next result, previous result | <kbd>⌘G</kbd>, <kbd>⇧⌘G</kbd> |
| Close the search or the card | <kbd>Esc</kbd> |
| Read the folder again | <kbd>⌘R</kbd> |

### Review

| Action | Shortcut |
| --- | --- |
| Next finding, previous finding | <kbd>⌘;</kbd>, <kbd>⇧⌘;</kbd> |
| **Apply** | <kbd>⌘Return</kbd> |
| **Stet** | <kbd>⌥⌘Return</kbd> |
| Show or hide the marks | <kbd>⇧⌘R</kbd> |

### Text

| Action | Shortcut |
| --- | --- |
| Undo, redo | <kbd>⌘Z</kbd>, <kbd>⇧⌘Z</kbd> |
| Bold, italic, strikethrough | <kbd>⌘B</kbd>, <kbd>⌘I</kbd>, <kbd>⇧⌘X</kbd> |
| Code, link, task | <kbd>⌘E</kbd>, <kbd>⇧⌘K</kbd>, <kbd>⌘L</kbd> |
| Heading 1 to 6, body text | <kbd>⌃1</kbd> to <kbd>⌃6</kbd>, <kbd>⌃0</kbd> |
| Indent, outdent | <kbd>⌘]</kbd>, <kbd>⌘[</kbd> |
| Insert a row above or below | <kbd>⌃⌘↑</kbd>, <kbd>⌃⌘↓</kbd> |
| Insert a column before or after | <kbd>⌃⌘←</kbd>, <kbd>⌃⌘→</kbd> |
| Delete the selected table rows, a table column | <kbd>⌃⌘⌫</kbd>, <kbd>⌃⇧⌘⌫</kbd> |
| New line without a new item | <kbd>⇧Return</kbd> |
| Move by a word, by a paragraph | <kbd>⌥←</kbd> <kbd>⌥→</kbd>, <kbd>⌥↑</kbd> <kbd>⌥↓</kbd> |
| Move to the start or the end of the line | <kbd>⌘←</kbd>, <kbd>⌘→</kbd> |
| Move to the start or the end of the document | <kbd>⌘↑</kbd>, <kbd>⌘↓</kbd> |
| Delete a word | <kbd>⌥⌫</kbd> |
| Delete to the start or the end of the line | <kbd>⌘⌫</kbd>, <kbd>⌘⌦</kbd> |
| Show emoji and symbols | <kbd>⌃⌘Space</kbd> |

Add <kbd>⇧</kbd> to a movement to select the text.
The usual macOS shortcuts with <kbd>⌃</kbd> also work, such as <kbd>⌃A</kbd>, <kbd>⌃E</kbd>, <kbd>⌃K</kbd>, and <kbd>⌃Y</kbd>.

### Pages and lists in the sidebar and in the panel

| Action | Shortcut |
| --- | --- |
| Move to the next or the previous list, button, or group of choices | <kbd>Tab</kbd>, <kbd>⇧Tab</kbd> |
| Select the next or the previous page, or the next or the previous filter of the findings | <kbd>→</kbd>, <kbd>←</kbd> |
| Select the next or the previous row | <kbd>↓</kbd>, <kbd>↑</kbd> |
| Open or close a folder | <kbd>→</kbd>, <kbd>←</kbd> |
| Open the selected row | <kbd>Return</kbd> or <kbd>Space</kbd> |
| Move the selected file to the Trash | <kbd>⌘⌫</kbd> |

In a document, <kbd>Tab</kbd> changes the text. To leave the document, press <kbd>⌘1</kbd>.
If a folder is open, the shortcut moves to the sidebar, and <kbd>⇧Tab</kbd> then leads to the panel.
