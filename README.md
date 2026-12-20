# Diffwright File Compare

A free file and folder comparison tool, written in Rust. No account, no licence key, no network.

| Compare | What you get |
|---|---|
| **Text** | Side-by-side lines, in-line highlights, copy a difference either way, edit and save, "differences only" view, ignore case / spaces / blank lines, patience algorithm |
| **Folders** | Two trees at once, by size and time (with tolerance, daylight-saving and time-zone rules) or by contents; copy, delete, double-click to open a pair |
| **Hex** | The exact bytes that differ in any file |
| **Pictures** | Side by side, difference map, ghost overlay, tolerance |
| **3-way merge** | Two edits of one original, with each conflict resolved by a click |

It looks and works like [Linewright](https://github.com/RogueAssassin): Graphite themes, the same
menus, icon strip, side bar with an information panel, tabs and status bar.

Diffwright is an independent project and is not affiliated with any other compare product.

## Keys

| Action | Key |
|---|---|
| Next / previous difference | `F8` / `F7` |
| Copy difference to right / left | `Alt+Right` / `Alt+Left` |
| Open files / folders | `Ctrl+O` / `Ctrl+Shift+O` |
| Save left / right | `Ctrl+S` / `Ctrl+Shift+S` |
| New text compare / close tab / reopen | `Ctrl+N` / `Ctrl+W` / `Ctrl+Shift+T` |
| Reload | `F5` |
| Side bar / full screen | `Ctrl+B` / `F11` |
| Text size | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |

Drop two files or two folders onto the window, or run `diffwright left right`.
Right-click in Explorer: **Open with Diffwright**.

## Safety

* Saving never changes a file's encoding: a UTF-8 byte-order mark is kept, and a file that is not
  valid UTF-8 can be viewed but not saved.
* Reload asks before it discards unsaved edits; closing a tab or the window asks too.
* Folder delete asks first. Copy refuses to copy an item onto itself or into itself.

## Privacy and managed devices

Diffwright makes no network connections, starts no other programs and installs no services.
It writes only its settings file. See [docs/IT.md](docs/IT.md).

## Install, build and sign

See [BUILDING.md](BUILDING.md). Settings are kept in `%APPDATA%\Diffwright`.

## Licence

[MIT](LICENSE) © Stephen Feil ([RogueAssassin](https://github.com/RogueAssassin)). Bundled
third-party material is listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
