import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { runParity } from './wasm-suite.mjs';
import * as core from '../js/node.mjs';
const fixtures=JSON.parse(await readFile(new URL('./reference.json',import.meta.url)));
if(process.env.ROLLZ_MATRIX)fixtures.push(...JSON.parse(await readFile(process.env.ROLLZ_MATRIX)));
const count=await runParity(core,fixtures);
assert.equal(count,fixtures.length);
console.log(`${count} PWA cases verified in Node WebAssembly`);
