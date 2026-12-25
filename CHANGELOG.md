# Changelog

## 1.16.0

### Text Compare

- A scroll bar under each side; the two move together.
- A line above the panes says when the two sides are identical, or differ only in ways the rules ignore.
- Rows are a little closer together.
- Code is coloured like Beyond Compare: mostly one colour, with keywords in bold, strings in green and comments
  as before.

### Faster

- Folder Sync and Folder Merge scan folders without opening each file for its size and date, and Sync compares contents several files at a time.
- Folder Compare scans large folders many times faster: sizes and dates come from the folder listing, names are paired without searching the whole folder for each one, and contents are read several files at a time.

## 1.15.2

### Faster

- Typing in Text Compare is about nine times quicker in large files: an edit is compared and coloured only around the change.
- Undo keeps what changed at each step instead of a full copy of both files, so it uses far less memory.

## 1.15.1

### Fixed

- Text Merge asks before closing with unsaved choices, and Reload warns once before discarding them.
- Two Folder Sync runs in the same second no longer share a backup folder.
- A backup's where.txt records the full path, even when a relative one was typed.
- Forgetting one saved session asks first (unless that confirmation is switched off in Options).
- Imported or hand-edited settings can no longer bind plain typing keys as shortcuts.
- Text Compare tooltips show your own shortcuts rather than the default ones.

## 1.15.0

Text Compare now handles more like a side-by-side editor:

* Click into either side and type: the cursor, selection (drag, Shift, double and triple click), arrow keys,
  Home, End, Page Up and Down, cut, copy, paste and undo all work on the text where it is shown. This replaces
  the single-line edit box.
* Rows are closer together, so about a third more lines fit.
* The line in use is ruled off across both sides and follows the cursor and Next / Previous Section.
* A bracket marks the lines that belong to one difference.
* Spaces are no longer blocked in bright colour in the panes; the row colour marks the line, as in the
  lines underneath, which show them.
* The two lines under the panes show spaces and tabs as marks, and the status bar shows line and column.
* Line numbers start hidden, also on existing installs. View > Line Numbers brings them back.

## 1.14.0

* Comparisons now use the full window width: the icon strip and side bar start hidden, also on existing installs.
  Ctrl+B or View > Side Bar brings them back.

## 1.13.0

* Text Compare colors differences by how much they matter: the characters that differ are red, and spacing at the
  ends of lines and added blank lines are minor differences, shown in blue. Minor differences can still be stepped
  through and copied; "Ignore minor differences" hides them. This starts switched on for existing installs too.
* Text Compare lines up the most alike lines inside a changed block, instead of pairing them in order.
* The Explorer right-click entry now reads Compare to "name".
* Fixed: a backup of a symbolic link now holds the file it points to, and copying a folder no longer writes through
  a link that is already on the other side.
* Fixed: Folder Sync ignored its choices in Options > Backups.
* Fixed: Undo in Text Edit could bring back the text of the file that was open before.
* Fixed: Text Compare and Text Merge now ask before saving over a file that changed on disk.

## 1.12.0

* Options > Backups: keep a copy of files before an editor or merge saves over them, or before Folder Compare copies
  over or deletes something, and choose the folder the copies go to. Folder Sync keeps its backups there too (it used
  the "sync-backup" folder before; copies already in it are left where they are).
* Options > Shortcuts: change or clear the keys for any command. Keys already in use are refused.
* Options > Colors: change the comparison and interface colors of the Dark and Light themes.
* Text Edit now uses the file type's tab width, indents new lines like the line above, and has Undo and Redo in the menu.
* Table Compare says "File not found" for a missing file.

## 1.11.0

* Options > Confirmations: choose whether deleting, copying over, syncing, merging and forgetting saved sessions ask
  first. Importing a settings file cannot switch a confirmation off.
* Folder Compare now asks before copying over something that already exists.

## 1.10.0

* New tool: Registry Compare. Two .reg files, or two registry keys typed as HKCU\Software\... on Windows, compared
  value by value, with a differences-only view. Nothing is written to the registry: a key is read by exporting it to
  a temporary file that is deleted straight away.
* New tool: Media Compare. Tags and properties of two audio files (MP3, FLAC, M4A, Ogg, WAV and others) side by
  side: title, artist, album, length, bit rate, sample rate and more. For pictures it shows format and pixel size.
  Video files show only their sound and tags. Reading audio uses the lofty library.
* New tool: Version Compare. The version details of two programs or libraries (.exe, .dll, .sys) side by side:
  version numbers, company, description, processor, header time stamp and whether a signature is present (it is not
  verified). The files are only read, so it works on Windows, macOS and Linux. Choose it for a file type in File
  Formats if you want those files to open in it.

## 1.9.0

* New tool: Folder Merge. Combine two folders that changed from a common original into a new, empty folder. Changes
  on one side are taken, text changed on both sides is merged when it can be, and conflicts are listed for you to
  settle or open in Text Merge. The three input folders are never changed.
* New tool: Folder Sync. Update both ways, one way, or mirror one folder onto the other. A preview lists every copy
  and deletion, each can be unticked, and nothing changes until you confirm. Replaced and deleted files are kept in
  the settings folder (sync-backup) unless you switch that off. Links and junctions are left alone, and a file that
  changed since the preview is skipped.
* New tool: Text Edit. Open or create one text file, with syntax colours, line numbers, find and go to line. The
  byte order mark and Windows line ends are kept, a file that is not UTF-8 is view-only, and saving over a file that
  changed on disk asks first. Files up to 5 MB.
* File Formats (Tools > File Formats, or Options): choose the tool, syntax colouring and tab width for each file
  extension. A format set here wins over a mod.

## 1.8.0

* New tool: Table Compare for CSV, TSV and other delimited files. The two tables sit side by side with a header that
  stays in view; changed cells, rows only on one side and columns only on one side are marked. Columns are matched by
  header name (or by position without a header row), and rows either by a key column you choose or, by default, by
  lining them up like lines of text so an inserted row does not shift the rest. The delimiter is detected or chosen;
  Trim, Case and Numbers rules decide what counts as a difference. Quoted values with commas, quotes and line breaks
  are read correctly. Table Compare has its own Options page, and `.csv`, `.tsv`, `.tab` and `.psv` files now open in
  it (switch that off in Options to keep using Text Compare). A mod can choose the tool with `"tool": "table"`.
* A file can be compared when the other one does not exist: the missing side shows as empty and is never written.
  Open the two paths from the command line, an Auto-saved entry or a saved session.
* Options > General can export, import and restore the settings. An imported file cannot switch on mod programs or
  the update check, and the list of opened files is not exported.
* Session > New Window starts a second window. Each window saves its settings when it closes, so the last one closed
  wins.
* Editing: an inserted line starts with the indent of the line above, and the status bar shows how many lines the
  Diffs and Same views hide. Both can be switched off on the Text Compare options page.

## 1.7.0

* Mods: JSON files in the `mods` folder next to the settings (Tools > Mods, Options > Mods). A mod can map file
  extensions to a tool (text, hex or picture) and a syntax colouring, add colour themes (View > Theme), and add menu
  commands. Each mod can be switched off, and the folder can be reloaded without restarting. A broken mod is listed
  with its error and ignored.
* Mod commands that start another program are off until "Allow mods to start programs" is ticked. No shell is used;
  `{left}` and `{right}` in the arguments become the two open paths.

## 1.6.0

* New Home page: a Sessions tree (New, Saved, and Auto-saved grouped by Today, Yesterday, the last 6 days and older) with
  a filter box, the chosen session's details with Open and Edit paths, and a launcher grid of all twelve tools. Files
  dropped on a tool icon open that tool. Tools not built yet are shown as Planned.
* Menus are now Session, File, Actions (folder compares), Edit, Search, View, Tools and Help. Home and Sessions buttons
  start every tool's toolbar. The window title names the tab and its tool.
* New Options window (Tools, Options) with a General page and a page for each tool; new settings for the Auto-saved list,
  the folder log and the starting state of syntax colours and visible spaces. Folder comparisons get a log pane (View, Log Pane).
* 3-Way Merge is now called Text Merge.

## 1.5.0

* Text compare: Home and Sessions buttons (save the comparison under a name, reopen saved or recent ones); a wider
  overview map with left and right lanes, a box showing what is on screen, and click or drag to scroll; the status
  bar is split into cells (difference count, section, line state, edit mode, load time); toolbar buttons are named
  Next Section and Prev Section and wrap onto a second row in a narrow window.

## 1.4.0

* Find (Ctrl+F, F3, Shift+F3) searches both files and marks every match; Go to Line (Ctrl+G) jumps to a line number in
  either file. Both open as a bar under the paths and switch the view back to All if the line was hidden.
* Text compare: syntax colours for Rust, C-family, Python, shell/TOML/YAML and JSON (Format menu, or pick the type from
  the info row); double-click or right-click a line to edit it in place, copy it across, insert or delete a line, with
  Undo/Redo (Ctrl+Z / Ctrl+Y); the info row now has menus for file type, encoding (BOM) and line ends (CRLF/LF convert);
  a recent-files drop-down beside each path; show spaces and tabs; and a footer with each side's line position.

## 1.3.0

* The text compare looks and works like the familiar two-pane compare tools: a toolbar with All / Diffs / Same, Context,
  Minor, Rules, copy, next/previous, swap, reload and edit; a date, size, encoding and line-end row under each path; red
  rows for differences and blue for ignorable ones; an amber copy arrow in each pane's margin at every difference; an
  overview strip down the left edge; the selected line pair in full under the panes; and the section count and load time
  in the status bar.
* Explorer right-click menu: "Select Left Side for Diffwright", then "Compare with <name>" on the other file or folder.

## 1.2.0

* Optional update check. Settings > Check for Updates Automatically (off by default) asks GitHub for the latest
  version when the program starts, and Help > Check for Updates Now does it once. A newer version shows an
  "Update" label in the status bar and in About, linking to its release page. Nothing is downloaded or run, and
  the request carries only the program name and version.

## 1.1.0

* Text compare shows both files side by side on aligned rows. A centre gutter joins each difference
  with a coloured band and arrows that copy it either way; lines missing on one side are hatched, and
  changed characters are highlighted inside changed lines. Shift + wheel (or a swipe) scrolls both sides.
* Folder compare now shows two mirrored panes (name, size, modified) with the verdict in the middle.
* Hex compare tints differing rows across both panes with a joining band and stripes where one file is shorter.
  Picture compare puts each picture in its own captioned pane with a match marker between them.
  Three-way merge shows left, original and right as aligned panes with bands between them, the merged
  result below, and the conflict choices on a header row above each conflict.

## 1.0.0

* First release: text, folder, hex and picture comparison, and three-way merge.
* Graphite dark and light themes, with the same menus, icon strip, side bar with an information
  panel, tabs and status bar as Linewright.
* Saving keeps a file's byte-order mark and refuses files that are not UTF-8; reload, tab close and
  exit ask before discarding unsaved edits; copy refuses to copy an item onto itself.
* Folder copy skips symbolic links and junctions instead of following them, so a link loop cannot
  hang a copy or pull in files from outside the folder; the status bar says how many were skipped.
* No network access. Windows installer (x64); macOS and Linux installers build from the same source.
