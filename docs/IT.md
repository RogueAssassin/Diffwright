# Diffwright for IT and security teams

What Diffwright does on a computer, so it can be allow-listed with confidence.

## Network

None. The program contains no networking code and no update check. The only link in the
interface (the author's GitHub page in the About window) opens in the user's own browser when clicked.

## Processes

Diffwright starts no other programs, scripts or services. It does not elevate itself.
The installer needs administrator rights once, to install to Program Files; the program does not.

## Files it reads and writes

| What | Where | When |
|---|---|---|
| Files and folders the user chooses | where the user points | read to compare; written only by Save, Copy or Delete, which the user starts (Delete asks first) |
| Settings and recent comparisons | `%APPDATA%\Diffwright\settings.json` (macOS `~/Library/Application Support/Diffwright`, Linux `~/.config/diffwright`) | on exit |
| Sample data for Help > Try a Sample | `%TEMP%\diffwright-sample` | only when that menu item is used |

## Registry

The installer writes the usual uninstall entry and the right-click entries
`Software\Classes\*\shell\Diffwright` and `Software\Classes\Directory\shell\Diffwright`
("Open with Diffwright"). The uninstaller removes them. The program itself writes none.

## Identity

* Publisher and product details are embedded in the program and the installer.
* The program, the uninstaller and the installer are Authenticode-signed (SHA-256, timestamped)
  in signed builds. Check with `Get-AuthenticodeSignature`.
* No packer, no obfuscation, no self-modifying code; the C runtime is linked in, so there are no extra DLLs.
* The manifest (embedded by Rust) requests `asInvoker`: no elevation, and long paths are enabled.

## Rolling it out

* Silent install: `diffwright_<version>_x64-setup.exe /S`.
* Application control (AppLocker / WDAC): allow by publisher once signed with your certificate,
  or by path under `C:\Program Files\Diffwright`.
* EDR (for example SentinelOne): allow by certificate or hash. A newly built, low-prevalence
  program can be held for review until it has reputation; submit the signed installer to the
  vendor, or add a certificate/hash exclusion in the management console.
