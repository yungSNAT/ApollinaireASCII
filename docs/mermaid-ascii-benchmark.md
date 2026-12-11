# Mermaid-to-ASCII rendering benchmark

On 12 December 2026, `apollinaire` v0.6.0 was benchmarked head to head on Linux x86-64 against
[beautiful-mermaid](https://github.com/lukilabs/beautiful-mermaid) v1.1.2 across 25 synthetic
Mermaid diagrams spanning 5 diagram families (flowchart, sequence, state, class and ER).
ApollinaireASCII won every pre-registered scored row across both single-process and per-launch
modes: 1.6x smaller than the rival's `node_modules` alone (excluding Node.js), 24.0x faster on
cold single-diagram rendering, 66.1x faster warm, 75.6x faster over 25 sequential launches,
75.2x faster in a single process rendering all 25 diagrams and 15.8x to 16.3x lower peak RSS.

## Results

| Metric | ApollinaireASCII v0.6.0 | beautiful-mermaid v1.1.2 (Node.js v22.23.5) | Ratio (other / Apollinaire) |
| --- | ---: | ---: | ---: |
| Installed payload (bytes) | 6,691,112 | 10,525,519 (`node_modules`, excl. Node.js) | 1.6x |
| Single diagram, cold median (range), ms | 18.378 (17.418 to 21.556) | 440.890 (424.882 to 461.847) | 24.0x |
| Single diagram, cold peak RSS median, KiB | 5,008 | 81,084 | 16.2x |
| Single diagram, warm median (range), ms | 2.546 (1.963 to 3.340) | 168.290 (160.574 to 187.574) | 66.1x |
| Single diagram, warm peak RSS median, KiB | 5,028 | 82,176 | 16.3x |
| 25 diagrams, 25 sequential launches, median (range), ms | 59.640 (57.414 to 62.402) | 4,509.673 (4,067.427 to 4,535.736) | 75.6x |
| 25 diagrams, 25 sequential launches, peak RSS median, KiB | 5,160 | 82,592 | 16.0x |
| 25 diagrams, 1 process rendering all 25, median (range), ms | 3.239 (2.986 to 4.284) | 243.534 (227.647 to 260.332) | 75.2x |
| 25 diagrams, 1 process rendering all 25, peak RSS median, KiB | 5,412 | 85,276 | 15.8x |

## Method

- **Machine:** Linux x86-64 (AMD Ryzen 7 4800H, 16 threads, 30.75 GiB RAM, CachyOS Linux 7.3.8, Node.js v22.23.5). Load average was `2.83 3.37 4.79` before timing and `4.91 3.80 4.89` afterwards.
- **Versions and artifacts:**
  - ApollinaireASCII v0.6.0 (`apollinaire-v0.6.0-x86_64-unknown-linux-musl.tar.gz`, SHA-256 `88da7a085dd1e1aaadb542f33557d7f3f8d5b104dce97fa9621da42dcfe1b1b6`; standalone static binary `6,691,112` bytes).
  - beautiful-mermaid v1.1.2 installed via `npm install --no-save beautiful-mermaid@1.1.2` into a scratch prefix (`node_modules` logical file size `10,525,519` bytes, excluding the Node.js runtime).
- **Corpus and correctness check:** 25 synthetic Mermaid diagrams (5 flowcharts, 5 sequence diagrams, 5 state diagrams, 5 class diagrams and 5 ER diagrams). Before timing, both tools rendered all 25 diagrams individually and in a single-process batch and passed programmatic verification confirming exit 0 and preservation of every expected node label in the ASCII output.
- **Matched launch modes:**
  - Single-diagram CLI: `apollinaire diagram <file.mmd>` against a minimal Node.js ESM wrapper calling `renderMermaidASCII(src, { useAscii: true })`.
  - 25 sequential launches: 25 individual process invocations per tool (3 interleaved rounds).
  - Single-process batch: `apollinaire diagram --markdown all25.md` against 1 Node.js process rendering all 25 diagrams via `renderMermaidASCII` (1 warm-up discard + 5 interleaved rounds).
- **Isolation and timing:** each trial ran inside an offline network namespace (`unshare -n`) under a fresh C `vfork` + `wait4` supervisor so `ru_maxrss` never carried peaks across runs. Cold single-diagram runs dropped the Linux page cache (`sync; echo 3 > /proc/sys/vm/drop_caches`) before each of 5 interleaved trials per tool; warm single-diagram runs discarded 1 trial and took 10 interleaved trials per tool.
- **Pre-registered manifest SHA-256:** `6b478aa4cace3baa5ab002b5c5fa46a6d6af7a7c8c5de3e52af93d8cd32b39f5`.

## Caveats

- `beautiful-mermaid` also renders SVG diagrams and themes; this benchmark measures ASCII rendering only.
- Comparisons are published only when ApollinaireASCII wins every pre-registered scored row; other pairings evaluated under the same protocol remain unpublished.
