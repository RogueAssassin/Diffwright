# Third-party notices

## Fonts

egui's default fonts (the `epaint_default_fonts` crate) are embedded, under the SIL Open Font
License 1.1 and the Ubuntu Font Licence 1.0. On Windows the program uses the system's Segoe UI
and Consolas when present; nothing from them is copied into Diffwright.

## Rust libraries

Diffwright is built from open-source Rust crates under permissive licences (MIT, Apache-2.0, BSD,
Zlib, ISC, BSL-1.0, Unicode-3.0, CC0 and similar), among them egui/eframe, image, lofty (audio tags), rfd, serde and
similar. `Cargo.lock` lists the exact versions, and `cargo metadata` reports each crate's licence.

## Update check

The optional update check uses `ureq` (MIT or Apache-2.0) and `rustls` (Apache-2.0, ISC or MIT) with the
`ring` cryptography library (its own ISC-style licence) and `webpki-roots`, the Mozilla root certificates
(CDLA-Permissive-2.0). They are used only when the user turns the update check on.
