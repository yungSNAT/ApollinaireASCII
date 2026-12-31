# Contributing

## The contract

Artwork stays printable ASCII: bytes 32 to 126, rows separated by line feeds, shown in the browser as DOM text. Do not add Unicode, Braille, colour, canvas, SVG or raster artwork output. Image and video files are fine as inputs.

## Reuse

Code, fonts and artwork from other projects need a licence that permits redistribution under MIT. Record their source and licence in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and, for anything bundled into the browser editor, `web/THIRD_PARTY_NOTICES.txt`. Original art is welcome.

## Clone

The history includes RASCII's 2022 build output, so clone without old file contents and let Git fetch them when needed:

```bash
git clone --filter=blob:none https://github.com/yungSNAT/ApollinaireASCII.git
```

## Checks

Run these before opening a pull request:

```bash
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo clippy --locked --target wasm32-unknown-unknown --no-default-features --features web --lib --tests -- -D warnings
cargo test-editor
```

New features and bug fixes come with tests in `tests/` or a `#[cfg(test)]` module. Editor changes come with a case in `src/web/tests.rs`, driven by pointer and keyboard as a user would; `cargo test-editor` runs them, and they need `wasm-bindgen-test-runner` from the pinned `wasm-bindgen-cli` 0.2.132 and `CHROMEDRIVER` set to a chromedriver matching an installed Chrome or Chromium. Check layout and anything the suite cannot reach, such as the system clipboard, by hand in a served `web/`. CI runs the native checks on Linux and Windows, drives `apollinaire edit` through a Windows pseudo console and runs the Python, Ruby and C# exports there (`tests/conpty.rs`; on Windows run it with `cargo test --release --test conpty -- --ignored`, which needs Python, Ruby and .NET 10 on `PATH`), runs the editor tests in headless Chrome, builds the editor and walks its Layers panel with real keystrokes (`tests/editor_keyboard.rs`, which needs the built `web/pkg` and `CHROMEDRIVER`; run it with `cargo test --test editor_keyboard -- --ignored`).

Changes to image, GIF, font, 3D model or project-file parsing should also survive the fuzz targets in `fuzz/`, which CI runs for 5 minutes each every Monday; `project_json` starts from the projects in `tests/fixtures/project_json`. They need a nightly toolchain and `cargo install cargo-fuzz`; run one with `cargo +nightly fuzz run decode_media` (or `font`, `model`, `project_json`, `thedraw`). A crash leaves its input in `fuzz/artifacts/`; turn it into a test before fixing it.

### Compare the npm and native commands

Run these commands from the repository root in Bash. CI uses Node.js 26, `wasm-bindgen-cli` 0.2.132 and `wasm-opt` from Binaryen 133. Set `APOLLINAIRE_BIN` as shown so the tests compare exit status, standard output and standard error.

```bash
target_dir=${CARGO_TARGET_DIR:-target}
cargo build --locked --release --target wasm32-unknown-unknown --no-default-features --features wasm-cli
wasm-bindgen "$target_dir/wasm32-unknown-unknown/release/apollinaire_ascii.wasm" --target web --out-dir npm/pkg --out-name apollinaire_diagram
wasm-opt -O3 npm/pkg/apollinaire_diagram_bg.wasm -o npm/pkg/apollinaire_diagram_bg.wasm
cargo build --locked --release --bin apollinaire
APOLLINAIRE_BIN="$target_dir/release/apollinaire" node --test npm/tests/cli.test.mjs
```
