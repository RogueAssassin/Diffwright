# Diffwright for IT and security teams

What Diffwright does on a computer, so it can be allow-listed with confidence.

## Network

By default none. The only network use is an optional update check, which is **off until the user turns it on**
(Settings > Check for Updates Automatically, or Help > Check for Updates Now for a single check):

* One HTTPS GET to `api.github.com` (`repos/RogueAssassin/Diffwright/releases/latest`), with a timeout of
  10 seconds, run on a background thread. The request carries only the name and version of the program
  (`User-Agent: Diffwright/<version>`): no machine, user or usage data.
* It reads the version number and release-page link from the reply, and only accepts a link that begins
  `https://github.com/RogueAssassin/Diffwright/`. A newer version shows an "Update" label in the status
  bar, which opens that page in the user's own browser when clicked.
* It never downloads or runs an installer. Updating means installing the signed release the usual way,
  or through your own software deployment.
* To keep it off for everyone, leave the setting alone (it is saved in the settings file as
  `check_updates`) or block `api.github.com` for the program. The program works the same with no network.

The other link in the interface (the author's GitHub page in the About window) opens in the browser when clicked.

## Processes

Diffwright starts no other programs, scripts or services. It does not elevate itself.
The installer needs administrator rights once, to install to Program Files; the program does not.

## Files it reads and writes

| What | Where | When |
|---|---|---|
| Files and folders the user chooses | where the user points | read to compare; written only by Save, Copy or Delete, which the user starts (Delete asks first) |
| Settings and recent comparisons | `%APPDATA%\Diffwright\settings.json` (macOS `~/Library/Application Support/Diffwright`, Linux `~/.config/diffwright`) | on exit |
| The left side picked in Explorer | `%APPDATA%\Diffwright\left-selection.txt` | when "Select Left Side for Diffwright" is used; deleted when the comparison starts |
| Sample data for Help > Try a Sample | `%TEMP%\diffwright-sample` | only when that menu item is used |

## Registry

The installer writes the usual uninstall entry and the right-click entries under `Software\Classes\*\shell` and
`Software\Classes\Directory\shell`: "Open with Diffwright" (`Diffwright`) and "Select Left Side for Diffwright"
(`DiffwrightSelectLeft`). The uninstaller removes them.

The program writes one more, for the current user only: choosing "Select Left Side" runs `diffwright --select-left`,
which adds "Compare with <name>" (`HKCU\Software\Classes\*\shell\DiffwrightCompareWith`, or the `Directory` equivalent
for a folder). Using it, or choosing another left side, removes it again. Nothing else is written outside the settings folder.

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

## Mods

Diffwright reads optional JSON "mods" from `%APPDATA%\Diffwright\mods`. They are data only: file types, colour
themes and menu commands. A mod command can start another program, so that is off by default
(Options > Mods > "Allow mods to start programs"); the program is started directly, without a shell, with the two
open paths as arguments. The setting is stored in `settings.json` (`allow_mod_programs`) and can be pre-set to
`false` by deployment tooling.
