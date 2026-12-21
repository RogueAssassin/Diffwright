# Security

## Reporting a problem

Please report security issues privately, through the repository's **Security > Report a
vulnerability** page on GitHub, not in a public issue. Include the version (Help > About Diffwright),
your system and the steps to reproduce. Expect a first reply within a week.

## What Diffwright does on a computer

Its only network use is an optional update check that is off by default (one request to GitHub for the latest version number; nothing is downloaded or run). It starts no other programs; it reads and writes only the files
you choose and its own settings file. Details for IT teams are in [docs/IT.md](docs/IT.md).

## Supported versions

Only the latest release receives fixes.

## Signed builds

Release installers are Authenticode-signed when a signing certificate is available. Check a
download with `Get-AuthenticodeSignature` and compare its SHA-256 with the one in the release notes.
