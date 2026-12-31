import {readFile} from 'node:fs/promises';
import * as wasm from '../pkg/rollz_core.js';
import {createCore} from './adapter.mjs';
wasm.initSync({module:await readFile(new URL('../pkg/rollz_core_bg.wasm',import.meta.url))});
export * from './adapter.mjs';
export const {parseFormula,parseFormulaInput,parseRollRequest,describeFormula,describeFormulaInput,describeRollRequest,parseAndValidateRollRequest,validateRollRequest,evaluateTokens,executeRoll,executeRollWithSource}=createCore(wasm);
