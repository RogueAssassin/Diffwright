# Building Diffwright

Rust (egui/eframe). Windows 10/11 and Server 2016+, x64.

## 1. Rust

Install from https://rustup.rs (stable). Either toolchain works:

* **Visual Studio route:** "Build Tools for Visual Studio" with "Desktop development with C++", then
  `rustup default stable-x86_64-pc-windows-msvc`. `build-installer.ps1` links the C++ runtime into the program.
* **MinGW route (how this copy was built):** `rustup default stable-x86_64-pc-windows-gnu` and a
  portable MinGW such as WinLibs. Put its paths in `.cargo/config.toml` (not kept in source control):

  ```toml
  [env]
  DW_WINDRES = "C:/path/to/mingw64/bin/windres.exe"
  DW_AR = "C:/path/to/mingw64/bin/ar.exe"

  [target.x86_64-pc-windows-gnu]
  rustflags = ["-C", "dlltool=C:/path/to/mingw64/bin/dlltool.exe"]
  ```

## 2. Build and test

```powershell
cargo build --release   # target\release\diffwright.exe
cargo test
```

`diffwright left right` opens a comparison. `--screenshot out.png [--demo text|folder|hex|image|merge]
[--show about]` saves a picture of the window, for checks.

After changing the icon in `src/icon.rs`, run `./packaging/make-icons.ps1` to redraw `packaging/icons`.

## 3. Installer

```powershell
./packaging/build-installer.ps1   # dist\diffwright_<version>_x64-setup.exe
```

Uses cargo-packager (NSIS); the first run installs it. Installs to Program Files, `/S` is silent.

## 4. Signing (needed for managed devices and for the public)

Signing is what makes SmartScreen, AppLocker/WDAC and endpoint protection such as SentinelOne
treat the program as a known publisher. Put the thumbprint of a code-signing certificate that is in
your Windows certificate store (with its private key) in the environment, then build:

```powershell
$env:DW_SIGN_THUMBPRINT = '<thumbprint>'
./packaging/build-installer.ps1
```

The program, uninstaller and installer are signed (SHA-256, timestamped) and the build fails if any
of the three is not. `DW_TIMESTAMP_URL` overrides the timestamp server.

| Audience | Certificate |
|---|---|
| Managed devices | A private or self-signed certificate works only after IT deploys it (Trusted Root and Trusted Publishers, by Intune or Group Policy). Or sign with your organisation's code-signing CA. |
| General public | A certificate from a publicly trusted authority: an OV or EV code-signing certificate, or Microsoft Artifact Signing (formerly Trusted Signing). A self-signed certificate does **not** satisfy SmartScreen or EDR on other people's PCs. |

Verify: `Get-AuthenticodeSignature dist\*.exe | Format-List`.

## What's in the source

| Path | What it is |
|---|---|
| `src/` | the program: `main.rs` (window and commands), `panels.rs` (menus, side bar, tabs, status), `theme.rs`, `chrome.rs`, `about.rs`, `home.rs`, one file per kind of comparison |
| `packaging/` | installer template, signing and icon scripts |
| `build.rs` | embeds publisher, version and icon in the .exe and records the build date |
| `docs/IT.md` | what the program does on a computer |
