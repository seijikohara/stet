# Use Stet

The guide is for people who installed Stet. For the installation, read the [README](../README.md#install).

- [Open documents](#open-documents)
- [Write](#write)
- [Work with a folder](#work-with-a-folder)
- [Review your text](#review-your-text)
- [Rules of the review](#rules-of-the-review)
- [Focus on one paragraph](#focus-on-one-paragraph)
- [Export, print, and copy](#export-print-and-copy)
- [Save documents](#save-documents)
- [Change the settings](#change-the-settings)
- [Supported Markdown](#supported-markdown)
- [What Stet stores](#what-stet-stores)
- [Solve a problem](#solve-a-problem)
- [Keyboard shortcuts](#keyboard-shortcuts)

## Open documents

| Goal | Action |
| --- | --- |
| Open a folder | Press <kbd>⌥⌘O</kbd>, or drop the folder on the window. |
| Open a file | Press <kbd>⌘O</kbd>, or drop the file on the window. |
| Create a document | Press <kbd>⌘N</kbd>. |
| Open a document of the folder by its name | Press <kbd>⌘P</kbd>, and type a part of the name. |
| Go to a heading of the document | Press <kbd>⇧⌘O</kbd>, and type a part of the heading. |
| Switch to a folder that you used before | Click the name of the folder at the top of the sidebar. |

- **Window:** Stet has one window with one folder. If you close the window with <kbd>⇧⌘W</kbd>, the app quits.
- **Tabs:** Stet shows tabs when two or more documents are open.
- **Next start:** Stet opens the last folder and its documents again. If the documents ended the last start, Stet [starts without them](#solve-a-problem).

The table lists the actions for the tabs:

| Goal | Action |
| --- | --- |
| Show a document | Click its tab, or press <kbd>⌃Tab</kbd> for the next document. |
| Close a document | Click the cross in its tab, or click the tab with the middle button of the mouse. |
| Close all other documents | Hold <kbd>⌃</kbd>, click the tab, and select **Close Others**. |
| Move a tab | Drag the tab to its new position. |

- **Unsaved changes:** A dot next to the name marks a document with unsaved changes.
- **Many tabs:** If the window has no space for all tabs, scroll the tabs to the side. Stet always shows the tab of the open document after a switch.

The bar at the bottom of the window describes the document:

- **Length:** The bar shows the number of words and the reading time. For a text that is mostly Japanese, the bar shows characters instead of words.
- **Position:** The bar shows the line and the column of the insertion point.
- **File:** The bar shows the [encoding](#encodings) and the line breaks, LF or CRLF.

## Write

Stet shows the finished document, and you write directly in the document.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/write-dark.png">
  <img src="images/write-light.png" alt="A document with headings, a code block, and a callout. The files are on the left, and the findings are on the right.">
</picture>

### See the Markdown signs

The signs, such as `**` and `##`, appear only on the line with the insertion point, or on all selected lines.
The other lines show their finished form.

| Part | With the insertion point inside |
| --- | --- |
| Paragraph, heading, or list item | The signs of the current line are visible. |
| Table | The table shows its source, with straight columns. |
| Code block | The first and the last line with the fences are visible. |
| Front matter | The settings at the start of the file are visible. |
| HTML | Stet always shows the source. |

Front matter is closed by default. To open or close the front matter, click **Front matter**.

### Format text

To see a toolbar with formats, select text with the pointer. You can also use the menu **Format** or a shortcut:

| Format | Shortcut |
| --- | --- |
| Bold, italic, strikethrough | <kbd>⌘B</kbd>, <kbd>⌘I</kbd>, <kbd>⇧⌘X</kbd> |
| Code | <kbd>⌘E</kbd> |
| Link | <kbd>⇧⌘K</kbd> |
| Heading 1 to 6 | <kbd>⌃1</kbd> to <kbd>⌃6</kbd> |
| Body text | <kbd>⌃0</kbd> |
| Task | <kbd>⌘L</kbd> |

- **Without a selection:** The format applies to the word at the insertion point.
- **Removal:** To remove the format, use the same shortcut again.
- **Link from the clipboard:** Select text, and paste an address that starts with `https://`, `http://`, or `mailto:`.

### Write lists and tasks

| Goal | Action |
| --- | --- |
| Start the next item | Press <kbd>Return</kbd>. |
| End the list | Press <kbd>Return</kbd> in an empty item. |
| Change the level of an item | Press <kbd>Tab</kbd> or <kbd>⇧Tab</kbd>. |
| Start a line without a new item | Press <kbd>⇧Return</kbd>. |
| Remove the sign of an item | Press <kbd>⌫</kbd> at the start of the item. |
| Complete a task | Click the checkbox. |

Stet keeps the signs of your lists. If you add an item to a numbered list, Stet corrects only the numbers after the item.

### Write tables

To edit a table, click the table.

| Goal | Shortcut |
| --- | --- |
| Go to the next or the previous cell | <kbd>Tab</kbd>, <kbd>⇧Tab</kbd> |
| Add a row below | <kbd>Return</kbd> or <kbd>⌃⌘↓</kbd> |
| Add a row above | <kbd>⌃⌘↑</kbd> |
| Add a column before or after | <kbd>⌃⌘←</kbd>, <kbd>⌃⌘→</kbd> |
| Delete the row, or all rows that the selection touches | <kbd>⌃⌘⌫</kbd> |
| Delete the column at the insertion point | <kbd>⌃⇧⌘⌫</kbd> |

- **Straight columns in the source:** Select **Format** > **Align Table Columns**. Stet adds spaces, and counts a Japanese character as two Latin letters. Stet never aligns a table without the command.
- **Header and last column:** The commands do not delete the header row or the only column, because a table needs both.
- **Extra cells:** If a row has more cells than the header, the extra cells have no column. **Delete Column** does nothing in an extra cell.

### Add images and code

Stet shows an image with its text as the caption, for example `![The queue](images/queue.png)`.

- **Path:** The path starts at the folder of the document. Save a new document before you add an image with a relative path.
- **Images on the Internet:** Stet shows only image files on your Mac. For an image on the Internet, Stet shows the address.
- **Changed images:** If another app changes an image, Stet can show the old image until the next start of Stet.
- **Colors of code:** Stet colors code blocks in about 25 languages, such as Rust, TypeScript, Python, SQL, and YAML. Write the language after the opening fence.
- **Wide content:** To read a wide table or a long line of code, scroll sideways.

### Open a link

Hold <kbd>⌘</kbd>, and click the link:

| Target | Result |
| --- | --- |
| A Markdown file | The document opens in Stet. |
| A heading | Stet scrolls to the heading. |
| Another file or a folder | The Finder shows the file or the folder. |
| An address that starts with `https:`, `http:`, `mailto:`, or `tel:` | Your web browser or another app opens the address. |
| Another address, such as `file:///…` | Stet does not open the address, because the address can start an app. |

### Find text in the document

1. Press <kbd>⌘F</kbd>, and type the text.
2. Press <kbd>⌘G</kbd> for the next result, or <kbd>⇧⌘G</kbd> for the previous result.
3. To close the search, press <kbd>Esc</kbd>.

The search field has three buttons: **Match the case**, **Match complete words**, and **Use a regular expression**.

### Replace text in the document

1. Press <kbd>⌥⌘F</kbd>, and type the text to find.
2. Press <kbd>⌥⌘F</kbd> again to move to the second field.
3. Type the new text.
4. Press <kbd>Return</kbd> to replace the current result and to go to the next result.

- **All results:** To replace all results in one step, click **Replace all**. Stet then shows the number of replacements.
- **Undo:** To restore the text, press <kbd>⌘Z</kbd>.
- **Empty field:** If the second field is empty, Stet removes the results.
- **All documents:** To change all documents of the folder, [replace text in the folder](#replace-text-in-the-folder).

If you search with a regular expression, the new text can use the groups of the expression:

| Text | Meaning |
| --- | --- |
| `$1`, `$2` | The text of the first or the second group |
| `${name}` | The text of the group `(?<name>…)` |
| `$$` | A dollar sign |

For example, search for `(\d+)/(\d+)`, and replace the results with `$2/$1`. Stet then changes `12/2026` to `2026/12`.

## Work with a folder

Stet works with ordinary folders, and adds no files to the folders.
The sidebar has three pages: **Files**, **Search**, and **Problems**.

### See the files

The page **Files** lists images and Markdown files (`.md`, `.markdown`, and `.mdx`). The list leaves out four kinds of entries:

- Hidden files
- Files that `.gitignore` or `.ignore` excludes
- Folders without documents and images
- The content of links to other folders

If you click an image, the Finder shows the image.

To use the commands in the table, hold <kbd>⌃</kbd>, and click a file or a folder:

| Command | Effect |
| --- | --- |
| **New Document Here** | Creates a document in the folder |
| **Rename…** | [Changes the name](#rename-a-file), and corrects the links to the file |
| **Show in Finder** | Opens a Finder window with the file |
| **Move to Trash** | Saves your changes, and moves the file to the Trash |

> [!NOTE]
> **Move to Trash** has an immediate effect. Stet does not ask first.

### Search the folder

1. Press <kbd>⇧⌘F</kbd>, and type the text.
2. Click a result. The document opens at the line of the result.

- **Number of results:** Stet lists the first 1,000 lines.
- **Unsaved changes:** Stet searches the saved files, and does not find unsaved changes.
- **Uncertain encoding:** Stet does not search a document with an uncertain [encoding](#encodings). A line above the results shows the number of the omitted documents.

To include the omitted documents in the search:

1. Click the line above the results. The page **Problems** opens.
2. Open each document with an uncertain encoding, and select its encoding.

### Replace text in the folder

1. [Search the folder](#search-the-folder), and click **Replace…** above the results.
2. Type the new text. The dialog lists each document with its lines after the change.
3. To keep the text of a document, clear its checkbox.
4. Click **Replace**, or press <kbd>Return</kbd> in the field.

The replacement follows the rules in the list:

- **All matches:** Stet replaces all matches in the selected documents, also after the first 1,000 lines.
- **Later changes:** If a file changed after the search, Stet keeps the file, and names the file in the message.
- **Uncertain encoding:** Stet does not change a file that can have several [encodings](#encodings), and names the file in the message. To include the file, open the file, and select its encoding.
- **Unsaved changes:** In an open document with unsaved changes, Stet changes only the text in the editor. The next save writes the file.
- **Empty field:** To remove the matches, leave the field empty, and click **Replace**. <kbd>Return</kbd> has no effect in an empty field.
- **Regular expressions:** The new text can use [groups](#replace-text-in-the-document).
- **Running command:** A replacement does not start while another replacement, a rename, or an undo changes files. Wait for the end of the other command.

To restore all files, click **Undo** in the message, or select **Edit** > **Undo Changes of Files**:

- **Limit of the undo:** Stet can undo only the last replacement in the folder or the last rename, until Stet quits or opens another folder.
- **Replacement without a change:** A replacement that changes no document keeps the undo of the command before the replacement.
- **Later changes:** If a file changed after the replacement, the undo keeps the file, and the message names the file.
- **Repeated undo:** If the undo does not restore a document, correct the problem, and select **Undo Changes of Files** again. The second undo changes only the remaining documents.

### Write links between documents

| Link | Target |
| --- | --- |
| `[Setup](guide/setup.md)` | A file, relative to the document |
| `[Setup](/guide/setup.md)` | A file, relative to the open folder or to the root of its Git repository |
| `[Limits](setup.md#time-limits)` | A heading, with the name that GitHub gives to the heading |
| `[[setup]]` | The nearest file with the name `setup` |
| `[[setup#Time limits]]` | A heading of the nearest file with the name `setup` |
| `[[setup\|How to start]]` | The same file as `[[setup]]`, with another text |

The page **Links** (<kbd>⌘5</kbd>) lists the links to the document and the links in the document.
To see the place of a link in the text, click the link in the list.

### Find broken links

To see the page **Problems**, press <kbd>⌘3</kbd>.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/links-dark.png">
  <img src="images/links-light.png" alt="The page Problems with three broken links on the left, and the page Links of a document on the right">
</picture>

| Message | Solution |
| --- | --- |
| **Add a target** | The link is empty. Write a path or an address. |
| **No file has this path** | Correct the path. If a file has a similar name, Stet suggests the name. |
| **No heading has this name** | Correct the part after `#`. |
| **The case of the letters differs** | Correct the letters, because the link can fail on another computer. |

Stet does not check two kinds of links:

- **Addresses on the Internet:** Stet does not use the network.
- **Paths that start with `/` and have no file:** A website can define the paths.

### Rename a file

1. Open the document, and select **File** > **Rename…**.
2. Type the new name. You can omit the extension. The dialog lists each document with a link to the file.
3. Click **Rename**.

Stet then does the work in a fixed order:

1. Stet saves the open documents of the folder, also if you turned off **Save automatically**.
2. Stet renames the file.
3. Stet corrects the links in the listed documents, and writes the documents immediately.

- **Folders:** You can also rename a folder in the sidebar. The command cannot move a file to another folder.
- **HTML:** Stet corrects `<a href>` and `<img src>`, but no other attributes, such as `srcset`.
- **Uncertain encoding:** Stet does not correct the links in a document that can have several [encodings](#encodings). The dialog and the message name the document. To include the document, open the document, and select its encoding before the rename.

Stet changes nothing if one of three conditions is true:

- **Failed save:** Stet cannot save an open document of the folder.
- **Changes by another app:** Another app changed a listed document in the meantime.
- **Protected files:** A document with a link is read-only or locked. Stet names the document.

To restore the name and all links, click **Undo** in the message, or select **Edit** > **Undo Changes of Files**:

- **Later changes:** If a document with a corrected link changed after the rename, the undo changes nothing, and names the document.
- **Protected files:** If a document with a corrected link is read-only or locked, the undo changes nothing, and names the document.
- **Later links:** The undo does not correct links that you wrote after the rename.
- **Stopped undo:** If the undo cannot write a document after the start, Stet keeps the remaining changes. Correct the problem, and select **Undo Changes of Files** again.

## Review your text

Stet reviews the text 0.4 seconds after your last change. For each finding, Stet draws a mark in the margin and a line below the words.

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

### Decide on a finding

1. Press <kbd>⌘;</kbd> to see the next finding, or click a mark. A card explains the problem.
2. Accept the suggestion, change the text, or keep the text:

   | Decision | Action |
   | --- | --- |
   | Accept the only suggestion | Press <kbd>⌘Return</kbd>, or click **Apply**. |
   | Accept one of several suggestions | Click the suggestion. |
   | Change the text yourself | Write in the document. Without a suggestion, the card has no button **Apply**. |
   | Keep your text | Press <kbd>⌥⌘Return</kbd>, or click **Stet**. |

- **Kept places:** Stet remembers the places that you keep. Stet does not mark a kept place again while the sentence stays the same.
- **Restored marks:** To see the kept places, press <kbd>⌘6</kbd>, and select **Kept**. To restore a mark, click **Review again**.
- **Hidden marks:** To hide or show all marks, click **Review** in the title bar, or press <kbd>⇧⌘R</kbd>.

### Know what the review reads

- **Reviewed text:** The review reads paragraphs, headings, lists, tables, and callouts.
- **Skipped text:** The review skips code, addresses, front matter, and quotations.
- **Language:** A paragraph with kana is Japanese for the review. All other paragraphs are English.

> [!NOTE]
> The review compares your text with fixed rules and word lists, and does not check the grammar. Read the text yourself too.

### Check the spelling

The spelling check is off by default, because the dictionaries of macOS contain few technical terms.

1. Press <kbd>⌘,</kbd>, and select **Review**.
2. Under **Spelling**, turn on **Check the spelling**.

Stet marks each word that macOS does not know. To replace the word, click a suggestion in the card.

- **Suggestions:** macOS supplies the suggestions when the card opens. The card shows up to five suggestions.
- **Languages:** macOS recognizes the language of each sentence. To select one language, open **System Settings** > **Keyboard**, click **Edit** next to the input sources, and change **Spelling**.
- **Skipped text:** The check skips Japanese paragraphs, code, addresses, front matter, and quotations.
- **Names:** The check skips words with a digit, an underscore, or a capital letter after the first letter. The check also skips capitalized words inside a sentence, except in German.
- **Your terms:** To accept a word in all documents, add the word to the [glossary](#use-your-own-words), and write the word into both fields.
- **Dictionary of macOS:** Stet never adds a word to the dictionary. Words that you taught macOS in other apps are also correct in Stet.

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

- **States:** The rule **Passive voice** accepts words that describe a state, such as `is installed`.
- **Requests:** The rule **“Please” in instructions** accepts a request for a favor, such as `Please report the problem`.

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
2. Under **Glossary**, type a word into **Word to avoid**.
3. Type a better word into **Word to write**.
4. Click **Add**.

- **Empty field:** If you leave **Word to write** empty, Stet marks the word without a suggestion.
- **Same word in both fields:** The [spelling check](#check-the-spelling) accepts the word.

## Focus on one paragraph

To turn the focus mode on or off, press <kbd>⇧⌘D</kbd>.

- **Hidden parts:** The focus mode hides the sidebar and the panel.
- **Colors:** The focus mode fades all paragraphs except the current one.
- **Position:** The current line stays in the middle of the window.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/focus-dark.png">
  <img src="images/focus-light.png" alt="A document in the focus mode without the sidebar and the panel. Only the paragraph with the insertion point has its full color.">
</picture>

## Export, print, and copy

| Goal | Action |
| --- | --- |
| Create a web page | Press <kbd>⇧⌘E</kbd>. |
| Create a PDF file | Select **File** > **Export as PDF…**. |
| Print | Press <kbd>⌥⌘P</kbd>. |
| Copy for an email or another editor | Press <kbd>⌥⌘C</kbd>. |
| Copy without Markdown signs | Select **File** > **Copy as Plain Text**. |
| Copy the Markdown source | Press <kbd>⌘C</kbd>. Other apps can also paste the text with its format. |

**Copy as HTML** (<kbd>⌥⌘C</kbd>) and **Copy as Plain Text** use the selection. Without a selection, both commands use the complete document.

### Know the content of a web page

An exported page is one HTML file with a table of contents. The page adapts to a light or dark appearance.

- **Images:** The file contains the images of your Mac. Images on the Internet stay links, and the message after the export states their number.
- **Omitted parts:** The page contains no front matter, no comments, and no scripts.
- **HTML in the document:** The page shows other HTML as text.
- **Links to pages:** Links such as `[[setup]]` become text if the links point to another file.

### Know the content of printed pages and PDF files

Printed pages and PDF files have the same content as an exported page, except for the differences in the list:

- **Images on the Internet:** The pages show the text of the image, because Stet does not use the network.
- **Colors:** The pages always have the colors of a light appearance.
- **Long lines:** Code and wide tables break into several lines, because paper does not scroll.
- **Paper:** The print dialog of macOS contains the paper size. A PDF file has the default paper size and the default margins of macOS.

## Save documents

Stet saves a document one second after your last change. If you turned off **Save automatically**, press <kbd>⌘S</kbd>.

- **Unsaved changes:** With **Save automatically** off, the title bar shows **Edited** until you save.
- **Unchanged places:** A save changes only the places that you edited. All other line breaks and spaces stay the same.
- **Line breaks:** A file can mix LF and CRLF. A new line has the same line break as the line at the insertion point.
- **Permissions and links:** A save keeps the permissions of the file, and follows symbolic links.
- **Hard links:** A save replaces the file. Another hard link to the file keeps the old text.

### Encodings

Stet finds the encoding of a file, and keeps the encoding when Stet saves. The bar below the document shows the name of the encoding.

| Encoding | Condition |
| --- | --- |
| UTF-8 | With or without a byte order mark. New documents use UTF-8 without the mark. |
| UTF-16 LE, UTF-16 BE | The file starts with a byte order mark. |
| Shift_JIS, EUC-JP | The bytes stay the same when Stet writes the unchanged text again. |

#### Select an uncertain encoding

If the bytes do not decide the encoding, Stet shows the text in each possible encoding, with the best match first.
Click **Open as …** next to the correct text.

- **Short Japanese text:** The bytes of a few words in Shift_JIS or EUC-JP can also be valid in UTF-8. Stet asks for the encoding if the text in UTF-8 has rare letters, such as `店名` with the bytes of `Ź̾`.
- **One or two characters:** Stet opens some short texts as UTF-8 without a question, because the bytes are letters of European languages. In EUC-JP, `他` has the bytes of `¾`, and in Shift_JIS, `ﾅｼ` has the bytes of `ż`.
- **Rare letters in UTF-8:** Stet can also ask about a file in UTF-8, such as a short text with `ș`. Click **Open as UTF-8**.
- **Folder:** The folder search, a replacement in the folder, and the correction of links include an uncertain file only after you select its encoding.
- **Remembered encoding:** Stet remembers an encoding after you select it, and after you convert a file to UTF-8. Stet also remembers the encoding when Stet writes a file, and the new bytes do not decide the encoding. The list has the last 500 files.
- **Changes by another app:** If another app changes the file, Stet finds the encoding again. If the new bytes do not decide the encoding, Stet asks again when you open the file.
- **Remembered Japanese encoding:** Stet asks each time you open a short text that is valid in UTF-8 and in the remembered Japanese encoding. When Stet starts, an unchanged document of the last session opens in its previous encoding without a question.
- **File without Japanese text:** If another app removes all Japanese text from a file, Stet keeps the Japanese encoding of the open document, or the remembered one. The next text of the other app can have the same encoding.
- **Open document:** If another app changes the file of an open document, and the encoding is then uncertain, Stet keeps your text and shows a message. Click **Try again**, and select the encoding.
- **Wrong selection:** To correct a selection, close the document, and open the document again. Stet asks again while the encoding is uncertain. After you select UTF-8, Stet asks again only if the text in UTF-8 has rare letters.

#### Write in Shift_JIS or EUC-JP

Shift_JIS and EUC-JP have only one form of some signs, and do not have all characters.

- **Similar signs:** When you type, paste, or replace text, Stet writes the form of the encoding:

  | Sign | Form in Shift_JIS and EUC-JP |
  | --- | --- |
  | `〜` | `～` |
  | `—` | `―` |
  | `‖` | `∥` |
  | `−` | `－` |
  | `¢` | `￠` |
  | `£` | `￡` |
  | `¬` | `￢` |

- **Search for similar signs:** Each search uses the form of the document. A search for `〜` finds `～` in a document in Shift_JIS or EUC-JP, but not in a document in UTF-8.
- **Links with similar signs:** A link to a file with one of the signs in its name needs UTF-8. Stet does not rename a file if a link in Shift_JIS or EUC-JP cannot contain the new name.
- **Missing character:** Stet does not save a document with a character that the encoding does not have, such as an emoji. A message names the first missing character. Click **Convert to UTF-8**, or remove the character.

To convert a document at any time, select **File** > **Convert to UTF-8**. The line breaks stay the same.

> [!IMPORTANT]
> You cannot undo the conversion.

### Drafts

A new document is a draft without a file. The title bar shows **Draft**.

- **Storage:** Stet stores drafts without a command, and opens all drafts again at the next start.
- **Name and folder:** To save a draft as a file, press <kbd>⌘S</kbd>. Stet deletes the draft only after the new file is complete.
- **Closed draft:** If you close a draft with text, Stet asks what to do. **Don’t save** deletes the text.

### Changes by other apps

If another app changes an open file, Stet compares the lines of both versions, and adds the changes to your text.
If the other app converted the line breaks of the whole file, Stet keeps the converted line breaks, also after an undo.

If both sides changed the same lines, Stet shows both versions above the document:

1. Compare **Your version** with **The version in the file**.
2. Click **Use this version** below the correct one.

- **Other lines:** Your selection changes only the lines of the two versions. The other lines stay the same, also if you or the other app changed the lines later.
- **More changes:** If the other app changes the same lines again before your selection, Stet shows the latest version of the other app.
- **Save:** Stet does not save automatically until you select a version.
- **Close:** If you close the document before the selection, Stet asks. **Save** replaces the other version with yours, and **Don’t save** keeps the file.
- **Deleted file:** If another app deletes the file, click **Create again** or **Save as…**.

### Quit

Stet saves all documents before the app quits, and waits for the end of the last save. If you open or change a document in the meantime, Stet saves the document too.

Stet asks only about documents in one of three states:

- You turned off **Save automatically**, and the document has changes.
- Another app changed the same lines, or deleted the file.
- The last save failed.

- **Documents without a save:** **Don’t save** has an effect only on the documents in the question. Stet still saves the other documents.
- **Failed save:** If a save fails, Stet does not quit, and shows the document with the problem.

#### Quit during a change of the folder

| Work in progress | Effect |
| --- | --- |
| A [replacement in the folder](#replace-text-in-the-folder), or its undo | Stet stops after the current document. The other documents keep their text. You cannot undo the finished part after the quit. |
| A [rename](#rename-a-file), or its undo | Stet first saves the open documents, and changes all links. |

If the rename fails, Stet does not quit, and shows the error.
To restore the changed files, correct the problem, and select **Edit** > **Undo Changes of Files**.

#### Log out, restart, or shut down

Stet follows the same rules if you select **Quit** in the Dock, log out, restart, or shut down the Mac.

macOS stops the logout in two cases:

- **Question:** Stet has to ask about a document. Answer the question, and log out again.
- **Long work:** The last save, a rename, or the current document of a replacement takes more than 2 seconds, for example on a slow network folder. Stet quits after the end of the work, and you can log out again.

## Change the settings

To open the settings, press <kbd>⌘,</kbd>. A change has an effect at once.

- **Pages:** Select a page in the list on the left. A click on a group below the page scrolls to the group.
- **Search:** Type a word into the field above the list. Stet then shows only the settings that contain the word.
- **Close:** Press <kbd>Esc</kbd>. If the search field contains text, the first <kbd>Esc</kbd> removes the text.

| Page | Setting | Default | Effect |
| --- | --- | --- | --- |
| **Editor** | **Text size** | 16 | Changes the size of the text, from 13 to 25 |
| **Editor** | **Text width** | **Medium** | Sets the length of a line to 60 (**Narrow**), 72 (**Medium**), or 88 (**Wide**) characters |
| **Editor** | **Line spacing** | **Regular** | Changes the distance between the lines |
| **Editor** | **Save automatically** | On | Saves one second after your last change |
| **Review** | **English**, **Japanese** | On | Reviews the paragraphs in the language |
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
| HTML | Stet shows the source, and does not run the HTML. |

- **Formulas and diagrams:** Stet shows formulas and Mermaid diagrams as text.
- **Writing direction:** Stet does not support languages that people write from right to left.

## What Stet stores

| Content | Location |
| --- | --- |
| Drafts | `~/Library/Application Support/Stet/Drafts` |
| The kept places, with the sentence and the path of the file | `~/Library/Application Support/Stet/kept.json` |
| The settings, the last folders and documents, the remembered encodings with the path and a checksum of each file, and the position of the window | `~/Library/Preferences/io.github.seijikohara.stet.plist` |
| The process ID of the running app. Stet locks the file, and therefore runs only once. | `io.github.seijikohara.stet.lock` in the temporary folder of your account (`$TMPDIR`) |

- **Damaged file:** If Stet cannot read a part of `kept.json`, Stet uses the rest, and keeps the original as `kept-unreadable.json`.
- **Network:** Stet does not use the network, and does not load images from the Internet. Stet passes external links to your web browser or another app.
- **Permission:** macOS asks for your permission before Stet reads files in folders such as **Documents** and **Downloads**. To change the permission, open **System Settings**, and select **Privacy & Security**.

## Solve a problem

| Problem or message | Solution |
| --- | --- |
| **Stet does not know the encoding of the file** | Convert the file to UTF-8 in another editor, and open the file again. |
| **Stet is not sure about the encoding of the file** | Open the file, and [select the correct text](#select-an-uncertain-encoding). The folder search then includes the file. If the document is open, click **Try again**. |
| **… has no character …** | Click **Convert to UTF-8**, or remove the character. |
| **Stet cannot save …** | Read the reason in the message. Correct the permissions or free some space, and click **Try again**. |
| **Stet cannot read …** | Correct the permissions of the file, and click **Try again**. To keep the text in another file, click **Save as…**. |
| **The file of this document is gone** | Click **Create again**. To use another name, click **Save as…**. |
| **Another application changed the same text** | [Select a version](#changes-by-other-apps) for each part. |
| **Stet did not open your documents** | The last start ended while Stet opened the documents. To open one document, press <kbd>⌘O</kbd>. To try all documents, click **Open again**. |
| **… already exists** | Select another name. |
| **The regular expression is not valid** | Correct the expression, or turn off **Use a regular expression**. |
| **Stet does not open this link** | The address can start an app. If you trust the address, copy the address to the app that opens it. |
| **… is open in another tab** | Close the document in the other tab, or use another name for **Save as…**. |
| **The link is broken** | Change the link, or create the file. The page **Problems** lists all broken links. |
| A file is not in the list | Look into `.gitignore`. Stet leaves out the files that `.gitignore` excludes. |
| An image does not appear | Read the message in brackets. The message names the reason, such as a missing file. |
| **The review is off** | Click **Show the marks**. |
| The review marks a correct sentence | Press <kbd>⌥⌘Return</kbd> to keep the text, or turn off the rule. |
| Typing is slow | Divide long paragraphs. A paragraph of about 100 KB slows down the editor. |
| A new file does not appear in the sidebar | Press <kbd>⌘R</kbd> to read the folder again. |

If a problem stays, [report the problem](https://github.com/seijikohara/stet/issues) with the text of the message.

## Keyboard shortcuts

To search the commands, press <kbd>⌘K</kbd>.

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

- **Selection:** To select text, hold <kbd>⇧</kbd> during a movement.
- **Shortcuts of macOS:** The text shortcuts of macOS with <kbd>⌃</kbd> also work, such as <kbd>⌃A</kbd>, <kbd>⌃E</kbd>, <kbd>⌃K</kbd>, and <kbd>⌃Y</kbd>.

### Tabs, pages, and lists

| Action | Shortcut |
| --- | --- |
| Move to the next or the previous list, button, or group of choices | <kbd>Tab</kbd>, <kbd>⇧Tab</kbd> |
| Move to the next or the previous tab or page | <kbd>→</kbd>, <kbd>←</kbd> |
| Move to the first or the last tab or page | <kbd>Home</kbd>, <kbd>End</kbd> |
| Show the document of the tab, or show the page | <kbd>Return</kbd> or <kbd>Space</kbd> |
| Select the next or the previous filter of the findings | <kbd>→</kbd>, <kbd>←</kbd> |
| Select the next or the previous row | <kbd>↓</kbd>, <kbd>↑</kbd> |
| Open or close a folder | <kbd>→</kbd>, <kbd>←</kbd> |
| Open the selected row | <kbd>Return</kbd> or <kbd>Space</kbd> |
| Move the selected file to the Trash | <kbd>⌘⌫</kbd> |

In a document, <kbd>Tab</kbd> changes the text. To leave the document with the keyboard:

1. Press <kbd>⌘1</kbd>. If a folder is open, the shortcut moves to the sidebar.
2. To go to the tabs of the documents from the list of files, press <kbd>Tab</kbd>.
3. To go to the panel, press <kbd>⇧Tab</kbd> until the panel has the keyboard.
