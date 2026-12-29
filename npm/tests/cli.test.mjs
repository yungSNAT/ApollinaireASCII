// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { EventEmitter } from 'node:events';
import { Readable } from 'node:stream';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import { loadWasm, parseDiagramArgs, readBoundedText, runCli } from '../lib/cli.mjs';

const TESTS_DIR = path.dirname(fileURLToPath(import.meta.url));
const BIN_SCRIPT = path.resolve(TESTS_DIR, '..', 'bin', 'apollinaire.mjs');
const NATIVE_BIN = process.env.APOLLINAIRE_BIN;

function capture() {
  let out = '';
  let err = '';
  return {
    stdout: { write: (chunk) => { out += chunk; } },
    stderr: { write: (chunk) => { err += chunk; } },
    get out() { return out; },
    get err() { return err; },
  };
}

test('loadWasm loads built bundle, caches it and fails clearly if missing', async () => {
  const first = await loadWasm();
  const second = await loadWasm();
  assert.equal(first, second);
  const caps = JSON.parse(first.diagram_capabilities());
  assert.equal(caps.families.length, 34);

  const emptyDir = fs.mkdtempSync(path.join(os.tmpdir(), 'apollinaire-no-wasm-'));
  try {
    await assert.rejects(() => loadWasm(emptyDir), /WASM bundle missing/);
  } finally {
    fs.rmSync(emptyDir, { recursive: true, force: true });
  }
});

test('parseDiagramArgs validates flags, values and errors', () => {
  assert.equal(parseDiagramArgs(['--help']).help, true);
  assert.equal(parseDiagramArgs(['-h']).help, true);
  const parsed = parseDiagramArgs([
    'in.mmd',
    '--max-width',
    '40',
    '--markdown',
    '--best-effort',
    '--budget',
    'strict',
    '-o',
    'out.txt',
  ]);
  assert.deepEqual(parsed, {
    input: 'in.mmd',
    maxWidth: 40,
    markdown: true,
    bestEffort: true,
    strictBudget: true,
    capabilities: false,
    output: 'out.txt',
    help: false,
  });
  assert.equal(parseDiagramArgs(['--budget', 'default', '-']).input, '-');
  assert.throws(() => parseDiagramArgs(['--max-width']), /requires a value/);
  assert.throws(() => parseDiagramArgs(['--max-width', 'abc']), /Invalid --max-width/);
  assert.throws(() => parseDiagramArgs(['--max-width', '4294967297']), /Invalid --max-width/);
  assert.throws(() => parseDiagramArgs(['--max-width', '999999999999999999999']), /Invalid --max-width/);
  assert.throws(() => parseDiagramArgs(['--budget', 'loose']), /Invalid --budget/);
  assert.throws(() => parseDiagramArgs(['--nope']), /Unknown option/);
  assert.throws(() => parseDiagramArgs(['a.mmd', 'b.mmd']), /Unexpected argument/);
});

test('readBoundedText enforces size limits, read errors and UTF-8 validation', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'apollinaire-read-'));
  try {
    const small = path.join(dir, 'small.mmd');
    fs.writeFileSync(small, 'graph LR\n  A --> B\n', 'utf8');
    assert.equal(await readBoundedText(small, Readable.from([]), 1024), 'graph LR\n  A --> B\n');

    await assert.rejects(
      () => readBoundedText(path.join(dir, 'missing.mmd'), Readable.from([]), 1024),
      /Cannot read/,
    );
    await assert.rejects(
      () => readBoundedText(small, Readable.from([]), 4),
      /exceeds the/,
    );

    const badUtf8 = path.join(dir, 'bad.bin');
    fs.writeFileSync(badUtf8, Buffer.from([0xff, 0xfd]));
    await assert.rejects(
      () => readBoundedText(badUtf8, Readable.from([]), 1024),
      /Text input must be UTF-8 containing printable ASCII/,
    );

    const badUtf16 = path.join(dir, 'bad16.bin');
    fs.writeFileSync(badUtf16, Buffer.from([0xff, 0xfe, 0xfd]));
    await assert.rejects(
      () => readBoundedText(badUtf16, Readable.from([]), 1024),
      /starts as UTF-16 text but is not valid UTF-16/,
    );

    const fromStdin = await readBoundedText('-', Readable.from(['graph LR\n  A --> B']), 1024);
    assert.equal(fromStdin, 'graph LR\n  A --> B');

    await assert.rejects(
      () => readBoundedText('-', Readable.from([Buffer.alloc(20, 65)]), 10),
      /Standard input exceeds the/,
    );

    const broken = new EventEmitter();
    const pending = readBoundedText('-', broken, 1024);
    broken.emit('error', new Error('boom'));
    await assert.rejects(() => pending, /Read failed: boom/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('readBoundedText preserves UTF-8 BOM and enforces growing-file cap', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'apollinaire-read-edge-'));
  try {
    const bom = path.join(dir, 'bom.mmd');
    fs.writeFileSync(bom, Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), Buffer.from('graph LR\n  A --> B\n')]));
    assert.equal((await readBoundedText(bom, Readable.from([]), 1024)).charCodeAt(0), 0xfeff);

    const exact = path.join(dir, 'exact.mmd');
    fs.writeFileSync(exact, '123456', 'utf8');
    const origFstat = fs.fstatSync;
    fs.fstatSync = () => ({ size: 1 });
    try {
      await assert.rejects(() => readBoundedText(exact, Readable.from([]), 4), /exceeds the/);
    } finally {
      fs.fstatSync = origFstat;
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('runCli covers help, version, capabilities and CLI validation errors', async () => {
  const helpIo = capture();
  assert.equal(await runCli([], helpIo), 0);
  assert.match(helpIo.out, /Usage: apollinaire diagram/);

  const subHelp = capture();
  assert.equal(await runCli(['diagram', '--help'], subHelp), 0);
  assert.match(subHelp.out, /--capabilities/);

  const verIo = capture();
  assert.equal(await runCli(['--version'], verIo), 0);
  // A release bumps Cargo.toml, which the WASM reports, and the npm package with it.
  const pkg = JSON.parse(fs.readFileSync(path.resolve(TESTS_DIR, '..', 'package.json'), 'utf8'));
  assert.equal(verIo.out, `apollinaire ${pkg.version}\n`);

  const capsIo = capture();
  assert.equal(await runCli(['diagram', '--capabilities'], capsIo), 0);
  assert.equal(JSON.parse(capsIo.out).families.length, 34);

  const badCaps = capture();
  assert.equal(await runCli(['diagram', '--capabilities', '-o', 'x.txt'], badCaps), 1);
  assert.match(badCaps.err, /does not accept export options/);

  const noInput = capture();
  assert.equal(await runCli(['diagram'], noInput), 1);
  assert.match(noInput.err, /requires an input/);

  const badCmd = capture();
  assert.equal(await runCli(['nope'], badCmd), 1);
  assert.match(badCmd.err, /Unknown command/);
});

test('runCli renders diagrams, writes create-new outputs and reports warnings/errors', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'apollinaire-cli-'));
  try {
    const outPath = path.join(dir, 'diagram.txt');
    const okIo = capture();
    assert.equal(
      await runCli(['diagram', '-', '--output', outPath], {
        ...okIo,
        stdin: Readable.from(['graph LR\n  A --> B']),
      }),
      0,
    );
    assert.match(fs.readFileSync(outPath, 'utf8'), /\+---\+/);

    const dupIo = capture();
    assert.equal(
      await runCli(['diagram', '-', '--output', outPath], {
        ...dupIo,
        stdin: Readable.from(['graph LR\n  A --> B']),
      }),
      1,
    );
    assert.match(dupIo.err, /Cannot create/);

    const beIo = capture();
    assert.equal(
      await runCli(['diagram', '-', '--best-effort'], {
        ...beIo,
        stdin: Readable.from(['graph LR\n  A[Start] --> B[Next]\n  B --> C[unterminated']),
      }),
      0,
    );
    assert.match(beIo.out, /Start/);
    assert.match(beIo.err, /^warning: line 3:/);

    const errIo = capture();
    assert.equal(
      await runCli(['diagram', '-'], {
        ...errIo,
        stdin: Readable.from(['notADiagram\n  A --> B']),
      }),
      1,
    );
    assert.match(errIo.err, /^apollinaire: /);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

function checkCaseResult(tc, wasmRun, nativeBin) {
  if (nativeBin) {
    const nativeRun = spawnSync(nativeBin, tc.args, {
      input: tc.input ?? undefined,
      shell: false,
    });
    assert.equal(wasmRun.status, nativeRun.status, `${tc.name}: exit status`);
    assert.equal(
      wasmRun.stdout.toString('utf8'),
      nativeRun.stdout.toString('utf8'),
      `${tc.name}: stdout parity`,
    );
    assert.equal(
      wasmRun.stderr.toString('utf8'),
      nativeRun.stderr.toString('utf8'),
      `${tc.name}: stderr parity`,
    );
    return;
  }
  const expected = tc.name.endsWith('-error') ? 1 : 0;
  assert.equal(wasmRun.status, expected, `${tc.name}: exit ${expected}`);
}

test('bin/apollinaire.mjs entrypoint executes help and restores exit code', async () => {
  const prevArgv = process.argv;
  const prevWrite = process.stdout.write;
  let captured = '';
  try {
    process.argv = [process.execPath, BIN_SCRIPT, '--help'];
    process.stdout.write = (chunk) => {
      captured += chunk;
      return true;
    };
    await import('../bin/apollinaire.mjs');
    assert.equal(process.exitCode, 0);
    assert.match(captured, /Usage: apollinaire diagram/);
  } finally {
    process.argv = prevArgv;
    process.stdout.write = prevWrite;
    process.exitCode = 0;
  }
});

test('bin/apollinaire.mjs matches native apollinaire diagram output and errors byte-for-byte', () => {
  const cases = [
    { name: 'capabilities', args: ['diagram', '--capabilities'], input: null },
    { name: 'flowchart', args: ['diagram', '-'], input: 'graph LR\n  A[Start] --> B[End]\n' },
    { name: 'sequence', args: ['diagram', '-'], input: 'sequenceDiagram\n  Alice->>Bob: Hello\n' },
    { name: 'state', args: ['diagram', '-'], input: 'stateDiagram-v2\n  [*] --> Ready\n  Ready --> [*]\n' },
    { name: 'sankey', args: ['diagram', '-'], input: 'sankey-beta\nSolar,Grid,60\nWind,Grid,40\nGrid,Homes,100\n' },
    { name: 'info', args: ['diagram', '-'], input: 'info\n  showInfo\n' },
    { name: 'radar', args: ['diagram', '-'], input: 'radar-beta\n  axis A, B, C\n  curve c1{10, 20, 30}\n' },
    { name: 'requirement', args: ['diagram', '-'], input: 'requirementDiagram\n  requirement r {\n    id: 1\n  }\n  element e {\n    type: svc\n  }\n  e - satisfies -> r\n' },
    { name: 'ishikawa', args: ['diagram', '-'], input: 'ishikawa-beta\n  Blurry Photo\n  Process\n    Out of focus\n  User\n    Shaky hands\n' },
    { name: 'venn', args: ['diagram', '-'], input: 'venn-beta\n  set A["Alpha"]\n  set B["Beta"]\n  union A,B["Shared"]\n' },
    { name: 'cynefin', args: ['diagram', '-'], input: 'cynefin-beta\n  complex\n    "Probe"\n  clear\n    "Act"\n' },
    { name: 'wardley', args: ['diagram', '-'], input: 'wardley-beta\n  anchor Customer [0.9, 0.7]\n  component Kettle [0.4, 0.3]\n  Customer -> Kettle\n' },
    { name: 'c4', args: ['diagram', '-'], input: 'C4Context\n  Person(u, "User")\n  System(s, "App")\n  Rel(u, s, "Uses")\n' },
    { name: 'usecase', args: ['diagram', '-'], input: 'usecase-beta\n  actor User\n  Login("Sign in")\n  User --> Login\n' },
    { name: 'eventmodeling', args: ['diagram', '-'], input: 'eventmodeling\n  tf 01 ui CartUI\n  tf 02 cmd AddItem\n  tf 03 evt ItemAdded\n' },
    { name: 'swimlane', args: ['diagram', '-'], input: 'swimlane-beta LR\n  subgraph Customer\n    Browse[Browse]\n  end\n  subgraph Store\n    Ship[Ship]\n  end\n  Browse --> Ship\n' },
    { name: 'agentflow', args: ['diagram', '-'], input: 'agentflow TB\n  flow review["Review"]\n    diff["Diff"]@{ shape: task }\n    lint["Lint"]@{ shape: tool }\n    diff --> lint\n  end\n' },
    { name: 'railroad-ir', args: ['diagram', '-'], input: 'railroad-beta\n  number = sequence(optional(terminal("+")), nonterminal("digit")) ;\n' },
    { name: 'railroad-choice', args: ['diagram', '-'], input: 'railroad-beta\n  sign = choice(terminal("+"), terminal("-")) ;\n' },
    { name: 'railroad', args: ['diagram', '-'], input: 'railroad-ebnf-beta\n  sign = "+" | "-" ;\n' },
    { name: 'railroad-abnf', args: ['diagram', '-'], input: 'railroad-abnf-beta\n  digit = %x30-39 ;\n' },
    { name: 'railroad-peg', args: ['diagram', '-'], input: 'railroad-peg-beta\n  end <- !. ;\n' },
    { name: 'zenuml', args: ['diagram', '-'], input: 'zenuml\n  Alice->Bob: Hello\n' },
    { name: 'subgraph', args: ['diagram', '-'], input: 'graph TD\n  A --> B\n  subgraph one [Group]\n    B --> C\n  end\n  one --> D\n' },
    { name: 'max-width', args: ['diagram', '-', '--max-width', '20'], input: 'graph LR\n  A[Alpha] --> B[Beta] --> C[Gamma]\n' },
    { name: 'markdown', args: ['diagram', '-', '--markdown'], input: '# Doc\n\n```mermaid\ngraph LR\n  A --> B\n```\n' },
    { name: 'best-effort', args: ['diagram', '-', '--best-effort'], input: 'graph LR\n  A[Start] --> B[Next]\n  B --> C[unterminated\n' },
    { name: 'strict-budget', args: ['diagram', '-', '--budget', 'strict'], input: 'graph LR\n  A --> B\n' },
    { name: 'unknown-kind-error', args: ['diagram', '-'], input: 'notADiagram\n  A --> B\n' },
    { name: 'bad-max-width-error', args: ['diagram', '-', '--max-width', '0'], input: 'graph LR\n  A --> B\n' },
    { name: 'bom', args: ['diagram', '-'], input: '\ufeffgraph LR\n  A --> B\n' },
    { name: 'bom-markdown', args: ['diagram', '-', '--markdown'], input: '\ufeff```mermaid\ngraph LR\n  A --> B\n```\n' },
    { name: 'bom-twice-error', args: ['diagram', '-'], input: '\ufeff\ufeffgraph LR\n  A --> B\n' },
    { name: 'tab-in-error', args: ['diagram', '-'], input: 'classDiagram\n  a\tb\n' },
    { name: 'invalid-utf8-error', args: ['diagram', '-'], input: Buffer.from([0xff, 0xfd]) },
    { name: 'utf16', args: ['diagram', '-'], input: Buffer.from('\ufeffgraph LR\n  A --> B\n', 'utf16le') },
    { name: 'utf16-bom-twice-markdown', args: ['diagram', '-', '--markdown'], input: Buffer.from('\ufeff\ufeff```mermaid\ngraph LR\n  A --> B\n```\n', 'utf16le') },
    { name: 'utf16-bom-twice-error', args: ['diagram', '-'], input: Buffer.from('\ufeff\ufeffgraph LR\n  A --> B\n', 'utf16le') },
    { name: 'utf16-big-endian', args: ['diagram', '-'], input: Buffer.from('\ufeffgraph LR\n  A --> B\n', 'utf16le').swap16() },
    { name: 'utf16-markdown', args: ['diagram', '-', '--markdown'], input: Buffer.from('\ufeff```mermaid\ngraph LR\n  A --> B\n```\n', 'utf16le') },
    { name: 'utf16-empty-error', args: ['diagram', '-'], input: Buffer.from([0xff, 0xfe]) },
    { name: 'utf16-odd-error', args: ['diagram', '-'], input: Buffer.from([0xff, 0xfe, 0x67]) },
    { name: 'utf16-surrogate-error', args: ['diagram', '-'], input: Buffer.from([0xff, 0xfe, 0x00, 0xd8]) },
  ];

  checkCaseResult({ name: 'synthetic-ok' }, { status: 0 }, '');
  checkCaseResult({ name: 'synthetic-error' }, { status: 1 }, '');

  for (const tc of cases) {
    const wasmRun = spawnSync(process.execPath, [BIN_SCRIPT, ...tc.args], {
      input: tc.input ?? undefined,
      shell: false,
    });
    checkCaseResult(tc, wasmRun, NATIVE_BIN);
  }
});
