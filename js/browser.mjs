import init,* as wasm from '../pkg/rollz_core.js';
import {createCore} from './adapter.mjs';
await init();
export * from './adapter.mjs';
export const {parseFormula,parseFormulaInput,parseRollRequest,describeFormula,describeFormulaInput,describeRollRequest,parseAndValidateRollRequest,validateRollRequest,evaluateTokens,executeRoll,executeRollWithSource}=createCore(wasm);
