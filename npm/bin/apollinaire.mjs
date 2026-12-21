#!/usr/bin/env node
// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

import { runCli } from '../lib/cli.mjs';

process.exitCode = await runCli(process.argv.slice(2));
