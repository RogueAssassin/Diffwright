# Building Diffwright

Rust (egui/eframe). Windows 10/11 and Server 2016+ (x64) is supported; macOS 11+ and Linux build from the same source but have not been tested yet.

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

Installers are made with cargo-packager (settings in `Cargo.toml` under `[package.metadata.packager]`), each on its own kind of system:

| System | Command | Output in `dist/` |
|---|---|---|
| Windows | `./packaging/build-installer.ps1` | `diffwright_<version>_x64-setup.exe` (installs to Program Files, `/S` is silent) |
| macOS | `./packaging/build-installer.sh` | `Diffwright.app`, `.dmg` |
| Linux | `./packaging/build-installer.sh` | `.deb`, `.AppImage` |

Releases are automatic: raise the version in `Cargo.toml` (and `Cargo.lock`), give it a `## X.Y.Z` section in `CHANGELOG.md`, and push to `main`. Once CI passes on all three systems it builds the installers and publishes the release. A version that is already released is not built again.

The **Installers** workflow can also be run by hand from the GitHub Actions tab, for a test build, or with **publish** ticked. If GitHub has no macOS runner free, tick **skip_macos** as well.

### macOS and Linux

macOS: `xcode-select --install`, then install Rust. Linux (Debian/Ubuntu): `sudo apt-get install build-essential pkg-config libgtk-3-dev libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`. Then `cargo build --release` as above. These two platforms are built by CI but have not been tried by hand yet.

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

### Signing in GitHub Actions

The Installers workflow signs the Windows installer when two repository secrets exist, and builds
it unsigned when they do not:

| Secret | Value |
|---|---|
| `WINDOWS_SIGN_PFX_BASE64` | the code-signing certificate with its private key as a `.pfx`, base64-encoded |
| `WINDOWS_SIGN_PFX_PASSWORD` | the password of that `.pfx` |

Encode the file with `[Convert]::ToBase64String([IO.File]::ReadAllBytes('cert.pfx')) | Set-Clipboard`,
then paste it into Settings > Secrets and variables > Actions. The workflow imports the certificate
for the build only, signs the program, uninstaller and installer, and fails the build unless every
file reports `Valid` with a timestamp, so a self-signed certificate is rejected there. Keep the
`.pfx` and its password out of the repository. Signing keys from an HSM or cloud service (an EV
token, Azure Artifact Signing) cannot be exported as a `.pfx`; those need that service's own
signing action instead.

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
