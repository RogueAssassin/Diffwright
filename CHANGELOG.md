# Changelog

## 1.0.0

* First release: text, folder, hex and picture comparison, and three-way merge.
* Graphite dark and light themes, with the same menus, icon strip, side bar with an information
  panel, tabs and status bar as Linewright.
* Saving keeps a file's byte-order mark and refuses files that are not UTF-8; reload, tab close and
  exit ask before discarding unsaved edits; copy refuses to copy an item onto itself.
* Folder copy skips symbolic links and junctions instead of following them, so a link loop cannot
  hang a copy or pull in files from outside the folder; the status bar says how many were skipped.
* No network access. Windows installer (x64); macOS and Linux installers build from the same source.
