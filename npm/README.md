# apollinaire-ascii

Turns Mermaid diagrams into printable ASCII, from Node.js. The renderer is the `apollinaire-ascii` Rust library compiled to WebAssembly, so it needs no browser, no other package and no network.

```sh
npx apollinaire-ascii diagram flow.mmd
npx apollinaire-ascii diagram --markdown README.md --output README.txt
```

`diagram` reads a file, or standard input when the file is `-`, and prints the drawing:

| Option | Effect |
| --- | --- |
| `--max-width <N>` | Fits the diagram within N columns (1 to 512) |
| `--markdown` | Replaces the fenced `mermaid` blocks in a Markdown file |
| `--best-effort` | Draws the longest valid part of a broken diagram and prints warnings |
| `--budget <default\|strict>` | Refuses text over the budget before layout |
| `--capabilities` | Prints the supported diagram types as JSON |
| `-o`, `--output <PATH>` | Writes to a new file and refuses one that exists |

It needs Node.js 20 or later. Installed globally, the command is `apollinaire`.

The [native command](https://github.com/yungSNAT/ApollinaireASCII#install-and-run-the-cli) also makes art, lettering and animation, and you can try it all in the [browser editor](https://yungsnat.github.io/ApollinaireASCII/).

MIT licence. `THIRD_PARTY_NOTICES.md`, `LICENSES/` and `DEPENDENCY_NOTICES.txt` hold the notices for the code it includes.
