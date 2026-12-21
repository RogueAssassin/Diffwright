# Contributing

Thanks for helping. Diffwright is a small Rust (egui) program; [BUILDING.md](BUILDING.md) has the setup.

1. Open an issue first for anything bigger than a small fix, so the direction is agreed.
2. Keep changes focused and match the existing style (`cargo fmt` is not enforced; follow the surrounding code).
3. Run `cargo test` and try the change in the window, in dark and light.
4. Behaviour that touches the user's files (save, copy, delete) needs a test and must never
   change data silently: ask first, or refuse with a message.
5. Do not add network access (the optional update check is the only exception), extra programs or new dependencies without discussing it: being
   safe to allow-list on managed computers is a goal ([docs/IT.md](docs/IT.md)).

By contributing you agree your work is released under the [MIT licence](LICENSE).
