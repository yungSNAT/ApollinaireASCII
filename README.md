<p align="center">
  <picture>
    <source media="(max-width: 600px) and (prefers-color-scheme: light)" srcset=".github/assets/banner-phone-light.svg">
    <source media="(max-width: 600px)" srcset=".github/assets/banner-phone.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/assets/banner-light.svg">
    <img src=".github/assets/banner.svg" width="100%" alt="ApollinaireASCII: Static art, lettering and animation in real ASCII text. Pixel art of a block letter A over a crimson cursor beside the ApollinaireASCII wordmark in slab-serif block letters.">
  </picture>
</p>

<div align="center">

[![Checks and browser](https://github.com/yungSNAT/ApollinaireASCII/actions/workflows/checks.yml/badge.svg?branch=master)](https://github.com/yungSNAT/ApollinaireASCII/actions/workflows/checks.yml)
[![Codecov](https://codecov.io/gh/yungSNAT/ApollinaireASCII/graph/badge.svg)](https://codecov.io/gh/yungSNAT/ApollinaireASCII)
[![Mutation score (ANSI decoding)](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FyungSNAT%2FApollinaireASCII%2Fmaster%2F.github%2Fmutation-score%2Fbadge.json)](.github/mutation-score/report.md)<br>
[![SonarCloud](https://sonarcloud.io/api/project_badges/measure?project=EquityBot_ApollinairesASCII&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=EquityBot_ApollinairesASCII)
[![Codacy code quality](https://app.codacy.com/project/badge/Grade/19438d30d3db4cb495f8ab71149625d4)](https://app.codacy.com/gh/yungSNAT/ApollinaireASCII/dashboard)
[![CodeQL](https://github.com/yungSNAT/ApollinaireASCII/actions/workflows/codeql.yml/badge.svg?branch=master)](https://github.com/yungSNAT/ApollinaireASCII/actions/workflows/codeql.yml)
[![dependency status](https://deps.rs/repo/github/yungSNAT/ApollinaireASCII/status.svg)](https://deps.rs/repo/github/yungSNAT/ApollinaireASCII)<br>
[![SLSA build provenance](.github/assets/badges/slsa.svg)](https://github.com/yungSNAT/ApollinaireASCII/attestations)
[![OpenSSF Scorecard](https://raw.githubusercontent.com/ryanduguid/.github/badges/yungSNAT/ApollinaireASCII.svg)](https://scorecard.dev/viewer/?uri=github.com/yungSNAT/ApollinaireASCII)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18335/badge)](https://www.bestpractices.dev/projects/18335)
[![OSV-Scanner](https://github.com/yungSNAT/ApollinaireASCII/actions/workflows/osv-scanner.yml/badge.svg?branch=master)](https://github.com/yungSNAT/ApollinaireASCII/actions/workflows/osv-scanner.yml)
[![VirusTotal](.github/assets/badges/virustotal.svg)](https://github.com/yungSNAT/ApollinaireASCII/releases/latest)<br>
[![release](https://badgen.net/github/release/yungSNAT/ApollinaireASCII/stable?label=release&color=66023C&labelColor=000000)](https://github.com/yungSNAT/ApollinaireASCII/releases/latest)
[![crates.io](https://badgen.net/crates/v/apollinaire-ascii?label=crates.io&color=66023C&labelColor=000000)](https://crates.io/crates/apollinaire-ascii)
[![docs.rs](https://docs.rs/apollinaire-ascii/badge.svg)](https://docs.rs/apollinaire-ascii)
[![rust: 1.99+](.github/assets/badges/rust.svg)](https://www.rust-lang.org/)
[![Editor: in browser](.github/assets/badges/editor.svg)](https://yungsnat.github.io/ApollinaireASCII/)
[![Licence: MIT](.github/assets/badges/licence.svg)](LICENSE.md)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/apollinaire-ascii/)

[What it does](#what-it-does) · [Install](#install-and-run-the-cli) · [Use the library](#use-the-library) · [Neovim and Emacs](#use-it-in-neovim-or-emacs) · [Browser editor](#build-the-browser-editor) · [Alternatives](#when-to-choose-something-else) · [FAQ](#frequently-asked-questions) · [Development](#development) · [Credits](#credits) · [Licence](#licence)

</div>

ApollinaireASCII is a free ASCII art generator for developers and anyone who works in plain text. It turns images, video, words and Mermaid diagrams into real, selectable ASCII characters, as a command-line tool, a Rust library and a [browser editor](https://yungsnat.github.io/ApollinaireASCII/) that needs no install.

- It pastes anywhere plain text goes, because every frame uses only printable ASCII, bytes 32 through 126.
- It covers several jobs: 161 original pieces, 24 FIGlet and TOIlet fonts, animated scenes, tables, trees and 34 Mermaid diagram types.
- It is private by default. The browser editor processes your files in the browser and has no upload endpoint, account or analytics.
- It is ready to run, with signed builds for Windows, macOS and Linux on x86-64 and ARM64, under the MIT licence.

![A ghost drawn in # and : characters floats up and down](docs/media/ghost.gif)

![The word ASCII, its letters built from its own letters, drips into a rippling pool](docs/media/leak.gif)

<sub>Previews of `apollinaire animate ghost` and `apollinaire animate leak --text "ASCII" --height 22 --frames 48 --fps 12`. The tools themselves output text, never images.</sub>

[Open the browser editor](https://yungsnat.github.io/ApollinaireASCII/) · [Effect showroom](https://yungsnat.github.io/ApollinaireASCII/showroom/) · [CLI guide](docs/CLI.md) · [Library example](examples/library.rs) · [API docs](https://docs.rs/apollinaire-ascii) · [crates.io](https://crates.io/crates/apollinaire-ascii) · [Research and provenance](docs/RESEARCH.md)

Line feeds separate rows when saved as text. The browser displays artwork in a `<pre>` using `textContent`. There are no image, SVG, canvas, Braille or Unicode block artwork outputs. Image and video files and the browser camera are accepted as conversion inputs.

## What it does

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-yungsnat-apollinaireascii-221b0c41/badge.svg)](https://www.tensorblock.co/mcp/servers/github-yungsnat-apollinaireascii-221b0c41)

| Area | Included |
| --- | --- |
| Static art | 161 original pieces in 7 categories (animals, nature, objects, characters, borders and dividers, emoticons, banners), searchable by name or tag; blank canvases, character editing, borders in 4 styles, with an optional title above a rule, or 8 box designs, with design files in the format of the boxes program, crops, flips, clipped composition and speech bubbles above any art or a cowsay `.cow` file's art, never run as Perl (`apollinaire say`) |
| Tables, trees and diagrams | `apollinaire table` draws rules around delimited rows. `apollinaire tree` draws an indented outline. `apollinaire diagram` renders [34 Mermaid diagram types](#how-do-i-turn-a-mermaid-diagram-into-ascii) in printable ASCII. Use `--max-width` to fit a column or `--markdown` to replace fenced diagrams in the output. In the browser editor, place the result as a stamp with the pointer or keyboard. |
| Lettering | 24 FIGlet and TOIlet fonts, including all 18 from FIGlet 2.2.5, plus filled block and outline styles; font-default, full-width, fitted and smushed layout for letters and lines; word wrap; multiline text; alignment; validated ASCII-only `.flf`, `.tlf` and TheDraw `.tdf` import (CLI and browser) |
| Animation | Ghost, rotating donut, wave, starfield, rain, fire, text reveal and scrolling text; dripping letters over a pool, a vortex, a tunnel, growing roots and falling bands, all shaded with your words; ribbons of dither that part around a title; twinkling stars, water ripples, fireworks, a kaleidoscope, plasma, lava, signal lines and a glowing horizon; 18 of the 22 scenes loop without a seam; deterministic seeds |
| Mazes, skies and patterns | Perfect mazes carved 4 ways, with the way through marked on request; night skies of moons, stars and asteroids; 10 repeating patterns (`apollinaire generate`) |
| Calligrams | Any art, lettering, converted photo or animation redrawn in the letters of a message, with its faint shading kept (`apollinaire transform art.txt calligram --message "..."`) |
| Text effects | Reveal, typewriter, decrypt, scatter, glitch, wipes in 4 directions, rain, wave, burn, an ordered dissolve and Conway's Game of Life, applied to any art or lettering, forwards or in reverse; set duration, FPS and seed |
| Media conversion | PNG, JPEG, GIF, WebP, BMP and PNM input; animated GIF timing; custom character ramps, aspect correction, transparency, inversion, gamma, contrast, dithering and edges, optionally drawn as `|`, `/`, `-` and `\` along their direction; characters matched to each cell's shape from all 95; presets in the browser editor; CLI batches and `https://` URLs; ANSI and CP437 art (`.ans`, `.asc`, `.nfo`, `.diz`, and UTF-8 ANSI as `.utf8.ans`) and XBIN, Artworx, iCE Draw, TundraDraw and BIN art (`.xb`, `.adf`, `.idf`, `.tnd`, and `.bin` on request) read as ASCII, with box drawing and shading mapped to ASCII characters, colour dropped and the SAUCE width kept; `.stl` (binary or text) and `.obj` 3D models drawn turning a full circle about one or 2 axes, shaded from a chosen light side with any ramp (`apollinaire model` and the browser editor's converter); REXPaint images (`.xp`) read the same way, each of their layers a layer in the browser editor |
| Video and camera | In the browser editor: any video the browser plays, sampled at 1 to 60 frames per second between chosen start and end times; a live text preview from the camera and timed recordings of 1 to 60 seconds. From the CLI: MP4, MOV, WebM, MKV, AVI, Ogg and MPEG files sampled at the same rates and times through an installed ffmpeg, which can pick a neighbouring frame in a video with a variable frame rate (`apollinaire image clip.mp4`) |
| Browser editor | Pencil, eraser, line, rectangle, ellipse, Bezier curve, fill, linear, radial and dithered character gradients, typing, area select/move/copy/paste/rotate and reusable art stamps on the character grid, each usable by keyboard; a character picker showing any of 5 built-in palettes or palettes added in the session, read from and saved as character palette JSON and usable as gradient or conversion characters; an option that keeps rectangles square and ellipses round; optional directional ASCII mirrors; diagram mode for joined `+-|` boxes, labels and arrows; up to 16 layers that share the frames, with show, hide, lock, show-only, reorder and merge, and named groups of neighbouring layers that show, hide, lock, show alone, move and delete together, saved in JSON and flattened in text and player exports; keyframes that move, stretch and turn a layer about an anchor, eased by 8 presets or a custom cubic curve drawn in ASCII, with line characters turning as the layer turns, shown in every export and CLI command; onion skin; select/copy text, timeline, frame-range timing/duplication/deletion/reordering, undo/redo, local file imports and opt-in local recovery |
| Export | Plain `.txt`, timed `.json` projects and standalone `.html` text players; code that plays the artwork as a React or Ink component, in OpenTUI, as a Bubble Tea program or as a Python, Ruby or C# program; from the CLI, asciicast v2 `.cast` recordings for asciinema's terminal and web players |
| Terminal | `apollinaire edit`: an interactive editor for `.txt` and `.json` files, with typing, mouse drawing, a chosen brush, frames, playback and undo, on Windows, macOS and Linux; `apollinaire play` for playback. Escape codes only move the cursor; saved artwork remains plain text |
| Neovim and Emacs | A Neovim plugin and an Emacs package that insert what any command prints, pass lines through `table`, `tree`, `diagram`, `say` or `transform` in place, and list what `check` finds where the editor's error list visits each problem; in Neovim, a live preview of each fenced Mermaid block below its source |
| AI agents | `apollinaire mcp` serves the artwork commands to AI agents as Model Context Protocol tools over stdio: art, lettering, speech bubbles, tables, trees, [Mermaid diagrams](#how-do-i-turn-a-mermaid-diagram-into-ascii) and Markdown replacement, image conversion, effects, scenes, generators, transforms and checks. Text and images are sent with each call, so the server reads and writes no files. With `--live` it also reads and changes frames and layers in the browser editor, including composite reads, dry runs and atomic multi-write batches, guarded by per-session project-generation revisions and optional SHA-256 content-digest checks, once you enter the port and token it gives under Connect an agent |

All maintained application logic is Rust, including the browser's DOM controls and file handling. HTML and CSS describe the interface. A small JavaScript loader starts WebAssembly; standalone HTML exports include a small JavaScript text player so each file works on its own.

## Install and run the CLI

Download the archive for your platform from [Releases](https://github.com/yungSNAT/ApollinaireASCII/releases/latest): Windows, macOS and Linux on x86-64 and ARM64, with `SHA256SUMS.txt`. Unpack it and put `apollinaire` on your `PATH`.

From v0.3.0, each archive has a signed build provenance attestation. To confirm an archive was built by this repository's release workflow from its release tag, run:

```sh
gh attestation verify apollinaire-v0.18.0-x86_64-unknown-linux-musl.tar.gz \
  --repo yungSNAT/ApollinaireASCII \
  --signer-workflow yungSNAT/ApollinaireASCII/.github/workflows/release.yml \
  --source-ref refs/tags/v0.18.0
```

From v0.4.2, each release also attaches the attestation itself as `apollinaire-<tag>.sigstore.json`. Add `--bundle apollinaire-v0.18.0.sigstore.json` to the command above to check an archive against that file instead of fetching the attestation from GitHub.

v0.3.0 was built before the account was renamed, so its attestation names EquityBot, a name this repository no longer holds. The `--source-digest` line pins the commit the v0.3.0 tag points to, so only an archive built from that commit passes:

```sh
gh attestation verify apollinaire-v0.3.0-x86_64-unknown-linux-musl.tar.gz \
  --repo EquityBot/ApollinaireASCII \
  --signer-workflow EquityBot/ApollinaireASCII/.github/workflows/release.yml \
  --source-ref refs/tags/v0.3.0 \
  --source-digest 16321293c603aba280536ccd6ad041fcaffa5b24
```

To build from source instead, install [Rust](https://www.rust-lang.org/tools/install) 1.99 or later, then build the [crates.io release](https://crates.io/crates/apollinaire-ascii):

```sh
cargo install --locked apollinaire-ascii
```

For unreleased changes on `master`, use `cargo install --locked --git https://github.com/yungSNAT/ApollinaireASCII apollinaire-ascii`.

For Mermaid diagrams only, run `npm install -g apollinaire-ascii` with Node.js 20 or later, then `apollinaire diagram flow.mmd`.

From v0.4.0, each archive holds shell completions in `completions/` and a manual page in `man/`, and the release attaches:

- `apollinaire_<version>_amd64.deb` and `_arm64.deb`, which install the command, manual page and bash, zsh and fish completions: `sudo apt install ./apollinaire_<version>_amd64.deb`.
- From v0.5.0, `apollinaire-<version>-1.x86_64.rpm` and `.aarch64.rpm`, which install the same files on Fedora, RHEL and openSUSE: `sudo dnf install ./apollinaire-<version>-1.x86_64.rpm`.
- A Scoop manifest: `scoop install https://github.com/yungSNAT/ApollinaireASCII/releases/latest/download/apollinaire.json`.
- A Homebrew formula, `apollinaire.rb`. Its copy in `Formula/` makes this repository a tap: `brew tap yungsnat/apollinaire https://github.com/yungSNAT/ApollinaireASCII`, then `brew install yungsnat/apollinaire/apollinaire`.

`cargo binstall apollinaire-ascii` then installs the release binary rather than building it. From v0.4.0, or a `--git` install, `apollinaire completions bash` (or `zsh`, `fish`, `powershell`) prints a completion script and `apollinaire man` prints the manual page.

```sh
apollinaire art ghost
apollinaire list --tag bird
apollinaire text "RUST" --font block
apollinaire text "Hello there, friend" --font slant --wrap 40 --horizontal fitted
apollinaire say "Hello there" --art cat --style rounded
apollinaire animate ghost --output ghost.json
apollinaire animate leak --text "LEAK" --format html --output leak.html
apollinaire art rocket | apollinaire transform - calligram --message "to the moon"
apollinaire text "HELLO" --font block | apollinaire effect decrypt - --output hello.json
apollinaire play ghost.json
apollinaire edit ghost.json
apollinaire image photo.png --width 80 --dither --output photo.txt
apollinaire image a.png b.gif https://example.com/c.png --width 72 --output-dir ascii
apollinaire import ghost.json --format html --output ghost.html
apollinaire import ghost.json --output ghost.cast
apollinaire import release.nfo --output release.txt
```

The checked toolchain is pinned in `rust-toolchain.toml`. Existing output files are never overwritten. Static artwork defaults to text; animations default to JSON so frames and timings are retained. Use `--format text --frame 0` to deliberately select one animated frame.

### How do I turn a Mermaid diagram into ASCII?

Run `apollinaire diagram chart.mmd` to read a file. Use `-` to read from standard input. For example, try this XY chart in a shell.

```sh
printf 'xychart-beta\n  x-axis [Jan, Feb]\n  bar [10, 20]\n' | apollinaire diagram -
```

```text
Jan | ###############............... 10.0
Feb | ############################## 20.0
```

ApollinaireASCII supports 34 Mermaid diagram families in pure Rust across the native CLI, Rust library, MCP server, browser WebAssembly editor and local WASM CLI. Every family emits deterministic printable ASCII (bytes 32 to 126) and supports `--max-width`, `--markdown`, `--best-effort` and `--budget strict` (refusing inputs over 64 KiB or 1,024 statements before layout; [the CLI guide](docs/CLI.md) lists the budgets). Accents, curly quotes, dashes, arrows and emoji in a chart's text are written in ASCII or left out, so `Café → ✅ open` draws as `Cafe -> [ok] open`. Run `apollinaire diagram --capabilities` to inspect the version and accepted keywords as JSON.

| Family | Keywords | ASCII layout engine |
| --- | --- | --- |
| `flowchart` | `flowchart`, `flowchart-elk`, `graph` | Layered rank and orthogonal routing (`TD`/`TB`/`BT`/`LR`/`RL`) with box-and-arrow joins, nested `subgraph` frames and node metadata |
| `sequence` | `sequenceDiagram` | Participant boxes, vertical lifelines, arrows, notes and framed control blocks (`loop`, `alt`, `opt`, `par`, `critical`, `break`) |
| `state` | `stateDiagram-v2`, `stateDiagram` | State boxes, `(*)` start/end markers, composite state containers and directed transitions |
| `class` | `classDiagram`, `classDiagram-v2` | Compartmented class boxes (stereotypes, fields, methods), multiplicities and UML connectors |
| `er` | `erDiagram` | Entity attribute blocks with Crow's Foot cardinality connectors |
| `gantt` | `gantt` | Dated horizontal schedule bars grouped by section, calendar rules (`excludes`/`includes`) and legend |
| `pie` | `pie` | 50-column proportional ASCII bars with percentages and optional `showData` values |
| `gitgraph` | `gitGraph`, `gitGraph:` | Branch lanes (`LR`/`TB`/`BT`), commit markers, tags, merges, cherry-picks and legend |
| `timeline` | `timeline` | Vertical time axis (`o`) with sectioned period branches (`o--`, `+--`) |
| `journey` | `journey` | Sectioned task rows with 1 to 5 score bars, mood faces and actor lists |
| `mindmap` | `mindmap` | Indentation tree with ASCII branch connectors and multiline labels |
| `block` | `block`, `block-beta` | Fixed or auto column grids, spans, nested block groups, block arrows and links |
| `architecture` | `architecture-beta` | Nested group containers, service boxes, junctions and directional port links (`L`/`R`/`T`/`B`) |
| `quadrant` | `quadrantChart` | 2-axis quadrant grid with labelled points and axis titles |
| `xychart` | `xychart-beta`, `xychart` | Horizontal scaled bar and line rows with axis labels and values |
| `kanban` | `kanban` | Multi-column board with wrapped cards and metadata lines |
| `treemap` | `treemap-beta`, `treemap` | Nested proportional boxes with weights, shares and ASCII fill bars |
| `packet` | `packet-beta`, `packet` | Header rows of 32 bits, or as many as `bitsPerRow` says and the width allows, with the first and last bit of each field |
| `treeview` | `treeView-beta`, `treeView` | Hierarchical directory outline with `|--` and `` `-- `` connectors |
| `sankey` | `sankey-beta`, `sankey` | Topological flow stages from 3-column CSV (`source,target,value`) with proportional flow bars |
| `info` | `info` | Framed version and diagram capability summary box (`showInfo`) |
| `radar` | `radar-beta`, `radar` | Multi-axis comparative scale rulers with curve markers, overlap detection (`*`), ticks and legend |
| `requirement` | `requirementDiagram` | Compartmented SysML requirement and element boxes with typed relationship arrows |
| `ishikawa` | `ishikawa-beta`, `ishikawa` | Cause-and-effect fishbone spine with alternating upper and lower nested cause branches |
| `venn` | `venn-beta`, `venn` | Framed set and overlap regions with custom labels, sizes and attached text items |
| `cynefin` | `cynefin-beta`, `cynefin` | 5-domain sense-making matrix (`COMPLEX`, `COMPLICATED`, `CONFUSION`, `CHAOTIC`, `CLEAR`) and transitions |
| `wardley` | `wardley-beta`, `wardley` | 2D visibility-vs-evolution coordinate grid with stage columns, evolution arrows, pipelines and dependencies |
| `c4` | `C4Context`, `C4Container`, `C4Component`, `C4Dynamic`, `C4Deployment` | C4 architecture elements, boundaries and labelled relationships (`Rel`, `BiRel`, `Rel_Back`, `RelIndex`) |
| `usecase` | `usecase-beta`, `usecase` | UML actors, system boundaries, use cases and directed `<<include>>`/`<<extend>>` relationships |
| `eventmodeling` | `eventmodeling` | Left-to-right Event Modeling time frames, namespace swimlanes, inline or referenced `data` blocks and `->>` relations |
| `swimlane` | `swimlane-beta`, `swimlane` | Each `subgraph` as a lane frame in the flowchart layout, with every flowchart node, link and direction |
| `agentflow` | `agentflow`, `agentflow-beta` | Typed agent/task/tool/decision/refdoc/action boxes, nested `flow` and `global` blocks, connectors, `@{ ... }` metadata and sequence/reference/failure edges |
| `railroad` | `railroad-beta`, `railroad`, `railroad-ebnf-beta`, `railroad-ebnf`, `railroad-abnf-beta`, `railroad-abnf`, `railroad-peg-beta`, `railroad-peg` | ASCII syntax railroad tracks across IR, EBNF, ABNF and PEG notations with choice branches, optional bypasses and repeat loops |
| `zenuml` | `zenuml` | ZenUML sequence syntax with participant annotators, sync/async/creation messages, return values, groups, comments, references, dividers and control blocks (`if`/`else`, `while`, `opt`, `par`, `critical`, `section`, `try`/`catch`) |

## Use the library

The library has no browser or CLI dependency when default features are disabled:

```toml
[dependencies]
apollinaire-ascii = { version = "0.18", default-features = false }
```

```rust
use apollinaire_ascii::{Animation, Canvas, SceneOptions, animation};

fn main() -> Result<(), String> {
    let mut canvas = Canvas::new(24, 6)?;
    canvas.rectangle(0, 0, 24, 6, b'#')?;
    canvas.text(3, 2, "HELLO, FRIEND")?;
    let still = Animation::still(canvas.finish());
    println!("{}", still.frames()[0].frame.text());

    let moving = animation::generate("ghost", &SceneOptions::default())?;
    let round_trip = Animation::from_json(&moving.to_json())?;
    assert_eq!(moving, round_trip);
    Ok(())
}
```

`Frame` is an immutable rectangular ASCII grid. `palette::Palette` reads and writes character palette files; `Canvas` provides validated, clipped drawing, including Bezier curves, flood fill, character gradient fill and diagram boxes and arrows that join with `+`; `Animation` owns equal-size frames, durations and loop behaviour. See [the format and limits](docs/FORMAT.md) and the [API documentation](https://docs.rs/apollinaire-ascii).

For a terminal interface built with ratatui, [apollinaire-ratatui](apollinaire-ratatui/README.md) draws lettering, catalogue pieces or any frame as a widget. Add it with `cargo add apollinaire-ratatui`.

## Use it in Neovim or Emacs

The Neovim plugin (Neovim 0.10 or later) and the Emacs package (Emacs 29.1 or later) in [`editors/`](editors/) run the `apollinaire` CLI, so they offer the commands of the version installed. CI tests both with Neovim 0.10.4 on Linux, macOS and Windows, with Emacs 29.1, 29.2 and 29.3 on Linux, and with Homebrew's and Chocolatey's current Emacs on macOS and Windows. With the repository cloned into your home folder (see [Development](#development)), add its folder to your configuration:

```lua
-- init.lua
vim.opt.runtimepath:append(vim.fn.expand("~/ApollinaireASCII/editors/nvim"))
```

```elisp
;; init.el
(add-to-list 'load-path (expand-file-name "~/ApollinaireASCII/editors/emacs"))
(require 'apollinaire)
```

| Neovim | Emacs | What it does |
| --- | --- | --- |
| `:Apollinaire art cat` | `M-x apollinaire RET art cat` | Inserts what the command prints: below the cursor line in Neovim, at point in Emacs |
| `:'<,'>Apollinaire table - --separator ,` | `M-x apollinaire` with the region active | Sends the lines or region on stdin, written `-` as on the command line, and replaces them with the output |
| `:ApollinaireCheck` | `M-x apollinaire-check` | Lists every problem `check` finds in the buffer, or the range or region: in the quickfix list in Neovim; in Emacs in `*apollinaire-check*`, where `next-error` visits each |
| `:ApollinairePreview` | | Toggles a preview of each fenced `mermaid` block in the buffer: what `apollinaire diagram` draws, shown as virtual lines below the closing fence while the source stays as written; `:ApollinairePreview!` draws every block again |

The preview needs no Node.js, no Tree-sitter parser and no browser. The block holding the cursor shows its source alone, in every window on that buffer, as do all blocks in Insert mode; a block that `diagram` cannot draw shows its error on one line instead, with the buffer's line number. Set `vim.g.apollinaire_preview = true` to start it in every Markdown buffer.

Arguments are split as a shell splits them, quotes included, but nothing is expanded and no shell runs; in Neovim on Windows a backslash outside quotes is kept as written unless it comes before whitespace or a quote. Quote a Windows path that holds a space or a quote or ends in a backslash: single quotes keep every backslash but cannot hold an apostrophe; inside double quotes a doubled backslash stands for one, so write a final backslash, and each of the 2 that start a network path, twice. A command that fails leaves the buffer as it was and shows its error. Set `vim.g.apollinaire_program` or `apollinaire-program` to run a program not on `PATH`. In Neovim, Tab completes the command name. `cargo run --manifest-path xtask/Cargo.toml -- editors target/debug/apollinaire` runs the Neovim, Emacs and Claude Code plugin tests headless.

### Claude Code inline Mermaid plugin

The zero-Node Claude Code plugin in [`editors/claude-code/`](editors/claude-code/README.md) bundles a `mermaid-ascii` skill and a `PostToolUse` hook (`apollinaire claude-hook`) that renders fenced `mermaid` blocks in Markdown files to pure printable ASCII previews without modifying the source file on disk, failing closed on invalid inputs. Load it with `claude --plugin-dir ~/ApollinaireASCII/editors/claude-code`.

## Build the browser editor

```sh
cargo build --locked --release --target wasm32-unknown-unknown --no-default-features --features web
cargo install --locked wasm-bindgen-cli --version 0.2.132
wasm-bindgen target/wasm32-unknown-unknown/release/apollinaire_ascii.wasm --target web --out-dir web/pkg --out-name apollinaire_ascii
```

Serve `web/` with a local HTTP server and open its URL. Opening `index.html` directly as a `file:` URL cannot load its WebAssembly module. GitHub Actions builds and deploys the same directory to GitHub Pages.

The editor processes files in your browser. It has no upload endpoint, account system, analytics or external font request. The camera is requested only when you choose Camera on, and every camera track stops when you turn it off, finish a recording or hide or leave the page. Camera frames are never sent over the network. The library and editor make no network requests; only the CLI downloads, and only an `https://` image URL you pass to `apollinaire image`.

Playback starts paused when reduced motion is requested and pauses when the page is hidden. Save JSON to keep all frames and their timings; text export saves the selected frame.

To reuse part of a drawing, select an area and choose **Save area as stamp** under the drawing options. Choose **Stamp art**, pick a saved stamp and drag to preview its placement. Release to place it, or use Space, the arrow keys and Space again; Escape cancels. The space toggle chooses between transparent spaces and overwriting the destination. Stamps stay in memory for this session only, up to 16 distinct entries and 1,000,000 cells in total. They survive frame and project changes but are not included in saved JSON; placed artwork is saved normally.

Flips move characters literally by default. Enable **Mirror directional characters when flipping** to reflect slash and bracket pairs horizontally, or slashes and `^`/`v` arrowheads vertically. Letters otherwise stay unchanged; leave the option off when `v` is text. The library exposes these choices through `Frame::mirror_horizontal` and `Frame::mirror_vertical`, alongside the existing literal flips.

Under **Edit characters and frames**, enter the first and last frame numbers and choose **Select frame range**. Both ends are included. Duplicate, delete and move operate on that range; **Apply duration to range** sets the duration of each selected frame. Duplication selects the copies and movement keeps their order. Each operation is one undo step, and undo/redo restores the active frame and selected range. At least one frame must remain. Manual seeking selects one frame; playback preserves the range. The library's `Animation` range methods use zero-based, end-exclusive Rust ranges.

Under **Local project recovery**, enable **Keep applied project edits in this browser** to save applied artwork and timings in IndexedDB after a short debounce. Recovery starts off on every page load; choose **Restore saved project** or **Discard saved recovery** when a saved project exists. Pausing retains the last saved project. Draft text, session stamps and undo history are excluded. Conflicting changes from another tab stop recovery and require an explicit choice. Discard removes the saved artwork and leaves only a revision marker to block stale writers. Conflicts, storage failures and a saved project found on load appear in the recovery panel and the main status line. A tab using recovery rechecks the saved record when you return to it. Browser clearing, eviction or a crash before a write completes can lose recovery data, so save JSON for a separate copy.

## Benchmark

On 12 December 2026, `apollinaire` v0.6.0 was benchmarked head to head on Linux x86-64 against `beautiful-mermaid` v1.1.2 across 25 synthetic Mermaid diagrams (5 flowcharts, 5 sequence, 5 state, 5 class and 5 ER): ApollinaireASCII was 1.6x smaller than the rival's `node_modules` alone (6,691,112 vs 10,525,519 bytes, excluding Node.js), 24.0x faster cold (18.378 vs 440.890 ms), 66.1x faster warm (2.546 vs 168.290 ms), 75.2x faster rendering all 25 diagrams in a single process (3.239 vs 243.534 ms) and used 15.8x to 16.3x less peak RSS (5,008 to 5,412 vs 81,084 to 85,276 KiB). See [docs/mermaid-ascii-benchmark.md](docs/mermaid-ascii-benchmark.md) for the method, checksums and caveats.

## When to choose something else

ApollinaireASCII suits you when the result has to stay plain text (README files, code comments, commit messages, terminals and chat) and you want art, lettering, diagrams and image conversion from one tool. The CLI, library and browser editor share one Rust core. Choose a comparable tool instead if you need:

- Colour, ANSI, Unicode or CP437 output: a comparable terminal-graphics library or colour ASCII editor.
- Banner lettering alone: a standalone FIGlet renderer (whose font format ApollinaireASCII reads).
- Diagrams alone: a comparable browser or desktop ASCII diagram editor.
- Image conversion alone: a comparable standalone image-to-ASCII converter.
- Terminal animation and effects in Python: a comparable Python animation framework or effect library.
- Video playback in a terminal through FFmpeg: a comparable terminal media player.
- Colour and image or video export in a browser editor: a comparable browser ASCII editor with colour and media export.
- Ready-made animated pieces to drop into a page: a comparable hosted snippet catalogue or package.

## Frequently asked questions

### How do I convert an image to ASCII art?

Run `apollinaire image photo.png --width 72`, or open the image in the [browser editor](https://yungsnat.github.io/ApollinaireASCII/). PNG, JPEG, GIF, WebP, BMP and PNM files work, and animated GIFs keep their timing.

### Can I make ASCII art without installing anything?

Yes. The browser editor runs in your browser and processes files there, with no account and no upload endpoint.

### Which Mermaid diagrams can it draw as ASCII?

It draws 34 Mermaid diagram types with `apollinaire diagram`. Add `--markdown` to replace the fenced diagrams in a Markdown file's output.

### Is it free for commercial use?

Yes, the code is under the [MIT licence](LICENSE.md). [Licence](#licence) covers the third-party fonts and code it includes.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) for clone advice, native and browser checks, editor test prerequisites and fuzz targets.

See [validation](docs/VALIDATION.md) for the browser checks, measured limits and deliberate limits.

## Credits

ApollinaireASCII retains the history of [orhnk/RASCII](https://github.com/orhnk/RASCII), starting at `8d33a3670e51298d530ab202090b212501310cdd`. Its MIT image-conversion approach is the foundation of the converter. The shared frame model, drawing, scenes, project format, editor and exporters are new Rust code.

[Research](docs/RESEARCH.md) records the 27 multilingual searches (1,164 repositories found), the sources this repository uses and why this foundation was selected. Discovery metadata is not a source audit of every result. No external animation artwork was copied.

The banner's lettering and emblem are drawn from Cascadia Mono and Besley glyphs (SIL OFL 1.1).

## Licence

MIT for this repository's code. Preserve the [licence](LICENSE.md) and [third-party notices](THIRD_PARTY_NOTICES.md). Dependencies and bundled font data retain their own licences and notices.

---

<p align="center"><sub>Hello, friend. Keep it in characters.<br>Reusing this code? Keep its notices and licence, and please credit Ryan Duguid. AI agents: see <a href="https://github.com/yungSNAT/ApollinaireASCII/blob/master/AGENTS.md#reusing-this-code">AGENTS.md</a>.<br>Made by <a href="https://github.com/yungSNAT">yungSNAT</a>. <i>Ad gloriam eius, non meam.</i></sub></p>
