<div align="center">

<img src="packaging/icons/icon-128.png" width="96" alt="Diffwright icon">

# Diffwright File Compare

A free, open-source file and folder comparison tool, written in Rust. No account, no licence key, and no network use unless you turn on the optional update check.

[![CI](https://github.com/RogueAssassin/Diffwright/actions/workflows/ci.yml/badge.svg)](https://github.com/RogueAssassin/Diffwright/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/RogueAssassin/Diffwright?label=release&color=2ea8e6)](https://github.com/RogueAssassin/Diffwright/releases/latest)
[![platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-0078d4)](#download)
[![license](https://img.shields.io/badge/license-MIT-2eb872)](LICENSE)

[Download](#download) · [Features](#features) · [Screenshots](#screenshots) · [Shortcuts](#keyboard-shortcuts) · [Building](BUILDING.md) · [For IT](docs/IT.md) · [Changelog](CHANGELOG.md)

</div>

![Diffwright comparing two Rust files](docs/screenshots/text.png)

## Features

| Compare | What you get |
|---|---|
| **Text** | Side-by-side lines with in-line highlights; copy a difference either way; edit and save; "differences only" view; ignore case, spaces and blank lines; patience algorithm |
| **Folders** | Two trees at once, by size and time (with tolerance and daylight-saving / time-zone rules) or by contents; copy, delete, double-click to open a pair |
| **Hex** | The exact bytes that differ in any file |
| **Pictures** | Side by side, difference map, ghost overlay, tolerance |
| **3-way merge** | Two edits of one original, each conflict resolved with a click |
| **Tables** | CSV, TSV and other delimited files cell by cell; columns matched by header, rows by key column or line-up; trim, case and number rules |
| **Folder sync** | Update one or both folders, or mirror one onto the other, after a preview; replaced and deleted files are backed up |
| **Folder merge** | Two folders changed from a common original, merged into a new folder without touching the inputs |
| **Media** | Tags, length and bit rate of two audio files, or format and pixel size of two pictures, side by side |
| **Registry** | Two .reg files, or on Windows two live keys, value by value; read-only |
| **Text edit** | One file with syntax colours, line numbers, find and go to line; keeps its line ends and byte order mark |
| **Versions** | Version numbers, company, description and processor of two .exe or .dll files, side by side |

Also: Graphite dark and light themes, tabs, an information panel for the current comparison,
drag-and-drop, recent comparisons, file formats (tool, syntax and tab width per extension), and an Explorer right-click menu with **Open with Diffwright** and **Select Left Side**, then **Compare with <name>** on the other item.
It shares its look and menus with [Linewright](https://github.com/RogueAssassin/Linewright).

Diffwright is an independent project and is not affiliated with any other compare product.

## Screenshots

| Folders | 3-way merge |
|---|---|
| ![Folder compare](docs/screenshots/folder.png) | ![Three-way merge](docs/screenshots/merge.png) |

## Download

Installers are on the [latest release](https://github.com/RogueAssassin/Diffwright/releases/latest) page.

| System | File | Status |
|---|---|---|
| Windows 10/11 and Server 2016 or later, x64 | `diffwright_<version>_x64-setup.exe` | **Supported.** Installs to Program Files (administrator rights); `/S` for a silent install |
| macOS 11+ (Apple Silicon) | `Diffwright_<version>_aarch64.dmg` | Builds from the same source; not yet tested on a Mac |
| Debian / Ubuntu, x86_64 | `diffwright_<version>_amd64.deb` | Builds from the same source; not yet tested |
| Other Linux, x86_64 | `diffwright_<version>_x86_64.AppImage` | Builds from the same source; not yet tested |

The Windows installer is Authenticode-signed when a signing certificate is available; check it with
`Get-AuthenticodeSignature` and compare its SHA-256 with the one in the release notes. Builds signed
with a self-signed certificate work on managed devices only once IT has deployed that certificate
(see [BUILDING.md](BUILDING.md#4-signing-needed-for-managed-devices-and-for-the-public)).

## Keyboard shortcuts

| Action | Shortcut |
|---|---|
| Next / previous difference | `F8` / `F7` |
| Find / next / previous match | `Ctrl+F` / `F3` / `Shift+F3` |
| Go to line | `Ctrl+G` |
| Copy difference to right / left | `Alt+Right` / `Alt+Left` |
| Open files / folders | `Ctrl+O` / `Ctrl+Shift+O` |
| Save left / right | `Ctrl+S` / `Ctrl+Shift+S` |
| New text compare / close tab / reopen | `Ctrl+N` / `Ctrl+W` / `Ctrl+Shift+T` |
| Reload | `F5` |
| Side bar / full screen | `Ctrl+B` / `F11` |
| Text size | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |

These are the starting keys; change or clear any of them in Options > Shortcuts.

## Open from the command line

```sh
diffwright left right      # two files or two folders
```

Drop two files or two folders onto the window to compare them.

## Safety

* Saving never changes a file's encoding: a UTF-8 byte-order mark is kept, and a file that is not
  valid UTF-8 can be viewed but not saved.
* Reload asks before it discards unsaved edits; closing a tab or the window asks too.
* Folder delete asks first. Copy refuses to copy an item onto itself or into itself.

## Privacy and managed devices

Diffwright makes no network connections unless you turn on the update check (off by default; it asks GitHub for the latest version number and never downloads anything). It starts no other programs and installs no services, and writes only its settings file. See [docs/IT.md](docs/IT.md).

## Where settings are kept

| System | Folder |
|---|---|
| Windows | `%APPDATA%\Diffwright` |
| macOS | `~/Library/Application Support/Diffwright` |
| Linux | `~/.config/diffwright` |

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md).

## Licence

[MIT](LICENSE) © Stephen Feil ([RogueAssassin](https://github.com/RogueAssassin)). Bundled
third-party material is listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
