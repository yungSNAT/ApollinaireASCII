// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const MAX_INPUT_BYTES = 16 * 1024 * 1024;
const MAX_WASM_USIZE = 0xffffffff;
const READ_CHUNK_BYTES = 64 * 1024;
const UTF16_MARKS = new Map([
  ['fffe', 'utf-16le'],
  ['feff', 'utf-16be'],
]);
const MODULE_DIR = path.dirname(fileURLToPath(import.meta.url));
const PKG_DIR = path.resolve(MODULE_DIR, '..', 'pkg');

const USAGE = `Usage: apollinaire diagram [OPTIONS] [INPUT]

Options:
  --max-width <N>            Fit the diagram within N columns (1 to 512)
  --markdown                 Replace fenced mermaid blocks in Markdown
  --best-effort              Render longest valid prefix and emit warnings
  --budget <default|strict>  Refuse text over budget before layout
  --capabilities             Print supported diagram families as JSON
  -o, --output <PATH>        Write output to a new file (refuses existing)
  -V, --version              Print version
  -h, --help                 Print help
`;

let cachedWasm = null;

export async function loadWasm(pkgDir = PKG_DIR) {
  if (pkgDir === PKG_DIR && cachedWasm) {
    return cachedWasm;
  }
  const jsPath = path.join(pkgDir, 'apollinaire_diagram.js');
  const wasmPath = path.join(pkgDir, 'apollinaire_diagram_bg.wasm');
  // nosemgrep: javascript_pathtraversal_rule-non-literal-fs-filename -- fixed bundle filenames inside the package pkg directory
  if (!fs.existsSync(jsPath) || !fs.existsSync(wasmPath)) {
    throw new Error(
      'WASM bundle missing in npm/pkg. Build with cargo --target wasm32-unknown-unknown --no-default-features --features wasm-cli and wasm-bindgen --target web.',
    );
  }
  const mod = await import(pathToFileURL(jsPath).href);
  // nosemgrep: javascript_pathtraversal_rule-non-literal-fs-filename -- fixed WASM filename inside the package pkg directory
  mod.initSync({ module: fs.readFileSync(wasmPath) });
  if (pkgDir === PKG_DIR) {
    cachedWasm = mod;
  }
  return mod;
}

function parseValueFlag(argv, index, flag) {
  const next = argv[index + 1];
  if (next === undefined) {
    throw new Error(`${flag} requires a value`);
  }
  return next;
}

function parseMaxWidth(raw) {
  if (!/^\d+$/.test(raw)) {
    throw new Error(`Invalid --max-width value: ${raw}`);
  }
  const parsed = Number.parseInt(raw, 10);
  if (!Number.isSafeInteger(parsed) || parsed > MAX_WASM_USIZE) {
    throw new Error(`Invalid --max-width value: ${raw}`);
  }
  return parsed;
}

function parseBudget(raw) {
  if (raw !== 'default' && raw !== 'strict') {
    throw new Error(`Invalid --budget value: ${raw} (expected default or strict)`);
  }
  return raw === 'strict';
}

function applyBoolFlag(opts, arg) {
  if (arg === '--markdown') {
    opts.markdown = true;
    return true;
  }
  if (arg === '--best-effort') {
    opts.bestEffort = true;
    return true;
  }
  if (arg === '--capabilities') {
    opts.capabilities = true;
    return true;
  }
  return false;
}

function applyDiagramOption(opts, argv, index) {
  const arg = argv[index];
  if (applyBoolFlag(opts, arg)) {
    return 0;
  }
  if (arg === '--max-width') {
    opts.maxWidth = parseMaxWidth(parseValueFlag(argv, index, arg));
    return 1;
  }
  if (arg === '--budget') {
    opts.strictBudget = parseBudget(parseValueFlag(argv, index, arg));
    return 1;
  }
  if (arg === '-o' || arg === '--output') {
    opts.output = parseValueFlag(argv, index, arg);
    return 1;
  }
  throw new Error(`Unknown option: ${arg}`);
}

export function parseDiagramArgs(argv) {
  const opts = {
    input: null,
    maxWidth: undefined,
    markdown: false,
    bestEffort: false,
    strictBudget: false,
    capabilities: false,
    output: null,
    help: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '-h' || arg === '--help') {
      opts.help = true;
      return opts;
    }
    if (arg.startsWith('-') && arg !== '-') {
      i += applyDiagramOption(opts, argv, i);
    } else if (opts.input === null) {
      opts.input = arg;
    } else {
      throw new Error(`Unexpected argument: ${arg}`);
    }
  }
  return opts;
}

function readStreamBounded(stream, limit, label) {
  const chunks = [];
  let total = 0;
  return new Promise((resolve, reject) => {
    stream.on('data', (chunk) => {
      const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
      total += buf.length;
      if (total > limit) {
        stream.destroy();
        reject(new Error(`${label} exceeds the ${limit / (1024 * 1024)} MiB input limit`));
        return;
      }
      chunks.push(buf);
    });
    stream.on('end', () => resolve(Buffer.concat(chunks)));
    stream.on('error', (err) => reject(new Error(`Read failed: ${err.message}`)));
  });
}

function readFdBounded(fd, filePath, limit, mib) {
  const chunks = [];
  let total = 0;
  const scratch = Buffer.allocUnsafe(Math.min(READ_CHUNK_BYTES, limit + 1));
  let bytesRead = fs.readSync(fd, scratch, 0, Math.min(scratch.length, limit + 1), null);
  while (bytesRead > 0) {
    total += bytesRead;
    if (total > limit) {
      throw new Error(`${filePath} exceeds the ${mib} MiB input limit`);
    }
    chunks.push(Buffer.from(scratch.subarray(0, bytesRead)));
    bytesRead = fs.readSync(fd, scratch, 0, Math.min(scratch.length, limit + 1 - total), null);
  }
  return Buffer.concat(chunks, total);
}

function readFileBounded(filePath, limit) {
  const mib = limit / (1024 * 1024);
  let fd;
  try {
    // nosemgrep: javascript_pathtraversal_rule-non-literal-fs-filename -- local CLI opens the explicit input file path read-only with a byte cap
    fd = fs.openSync(filePath, 'r');
  } catch (err) {
    throw new Error(`Cannot read ${filePath}: ${err.message}`);
  }
  try {
    const stat = fs.fstatSync(fd);
    if (stat.size > limit) {
      throw new Error(`${filePath} exceeds the ${mib} MiB input limit (${stat.size} bytes)`);
    }
    return readFdBounded(fd, filePath, limit, mib);
  } finally {
    fs.closeSync(fd);
  }
}

export async function readBoundedText(inputPath, stdin, limit = MAX_INPUT_BYTES, markdown = false) {
  const bytes =
    inputPath === '-'
      ? await readStreamBounded(stdin, limit, 'Standard input')
      : readFileBounded(inputPath, limit);
  // `>` in Windows PowerShell 5.1 writes UTF-16 with a byte order mark.
  const utf16 = UTF16_MARKS.get(bytes.toString('hex', 0, 2));
  // Markdown is written back as UTF-8, so it keeps a UTF-8 mark and loses a UTF-16 one.
  const ignoreBOM = !(utf16 && markdown);
  try {
    return new TextDecoder(utf16 ?? 'utf-8', { fatal: true, ignoreBOM }).decode(bytes);
  } catch {
    throw new Error(
      utf16
        ? 'The input starts as UTF-16 text but is not valid UTF-16'
        : 'Text input must be UTF-8 containing printable ASCII',
    );
  }
}

function writeOutput(outputPath, text, stdout) {
  if (outputPath === null) {
    stdout.write(text);
    return;
  }
  try {
    // nosemgrep: javascript_pathtraversal_rule-non-literal-fs-filename -- local CLI writes to the explicit --output path with wx create-new flag
    fs.writeFileSync(outputPath, text, { encoding: 'utf8', flag: 'wx' });
  } catch (err) {
    throw new Error(`Cannot create ${outputPath}: ${err.message}`);
  }
}

function hasExtraDiagramArgs(opts) {
  return [
    opts.output !== null,
    opts.input !== null,
    opts.maxWidth !== undefined,
    opts.markdown,
    opts.bestEffort,
    opts.strictBudget,
  ].some(Boolean);
}

async function runDiagram(rest, { wasmLoader, stdin, stdout, stderr, limit }) {
  const opts = parseDiagramArgs(rest);
  if (opts.help) {
    stdout.write(USAGE);
    return 0;
  }
  if (opts.capabilities) {
    if (hasExtraDiagramArgs(opts)) {
      throw new Error('diagram --capabilities does not accept export options or other diagram arguments');
    }
    const wasm = await wasmLoader();
    stdout.write(`${wasm.diagram_capabilities()}\n`);
    return 0;
  }
  if (opts.input === null) {
    throw new Error('diagram requires an input file path or `-` for stdin');
  }
  const source = await readBoundedText(opts.input, stdin, limit, opts.markdown);
  const wasm = await wasmLoader();
  const envelope = JSON.parse(
    wasm.render_diagram(source, opts.maxWidth, opts.strictBudget, opts.bestEffort, opts.markdown),
  );
  if (!envelope.ok) {
    throw new Error(envelope.error);
  }
  for (const warn of envelope.warnings) {
    stderr.write(`warning: line ${warn.line}: ${warn.message}\n`);
  }
  writeOutput(opts.output, envelope.output, stdout);
  return 0;
}

async function dispatchCli(cmd, rest, ctx) {
  if (!cmd || cmd === '-h' || cmd === '--help') {
    ctx.stdout.write(USAGE);
    return 0;
  }
  if (cmd === '-V' || cmd === '--version') {
    const wasm = await ctx.wasmLoader();
    const caps = JSON.parse(wasm.diagram_capabilities());
    ctx.stdout.write(`apollinaire ${caps.version}\n`);
    return 0;
  }
  if (cmd !== 'diagram') {
    throw new Error(`Unknown command: ${cmd} (expected diagram)`);
  }
  return runDiagram(rest, ctx);
}

export async function runCli(
  argv,
  {
    wasmLoader = loadWasm,
    stdin = process.stdin,
    stdout = process.stdout,
    stderr = process.stderr,
    limit = MAX_INPUT_BYTES,
  } = {},
) {
  try {
    const [cmd, ...rest] = argv;
    return await dispatchCli(cmd, rest, { wasmLoader, stdin, stdout, stderr, limit });
  } catch (err) {
    stderr.write(`apollinaire: ${err.message}\n`);
    return 1;
  }
}
