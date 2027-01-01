// GPL-3.0-only. Compatibility layer for Rollz PWA and @rollz/core consumers.
export const MAX_FAVORITES = 30;
export const RANDOM_ORG = 'https://www.random.org/integers/';
export const DEFAULT_MAX_REPEAT_COUNT = 20;
export const DEFAULT_MAX_FORMULAS_PER_REQUEST = 10;
export const DEFAULT_MAX_DICE_PER_FORMULA = 100;
export const DEFAULT_MAX_INPUT_LENGTH = 500;
export class RollValidationError extends Error {}
export const normalizeRollMode = (mode = {}) => ({advantageMode:!mode?.successMode&&['advantage','disadvantage'].includes(mode?.advantageMode)?mode.advantageMode:'none',successMode:Boolean(mode?.successMode)});
export function resolveLimits(overrides = {}) {
  const defaults={maxRepeatCount:20,maxFormulasPerRequest:10,maxDicePerFormula:100,maxInputLength:500};
  return Object.fromEntries(Object.entries(defaults).map(([k,v])=>{
    const n=overrides[k]??v; if(!Number.isSafeInteger(n)||n<1)throw new RollValidationError(`Invalid ${k}`);return [k,n];
  }));
}
function validNumbers(numbers,count,min,max){return Array.isArray(numbers)&&numbers.length===count&&numbers.every(n=>Number.isSafeInteger(n)&&n>=min&&n<=max);}
export async function fetchFromRandomOrg(count,min,max){
  if(!Number.isSafeInteger(count)||count<1||count>10000||!Number.isSafeInteger(min)||!Number.isSafeInteger(max)||min<1||max<min||max>1_000_000_000)throw new Error('Invalid draw dimensions');
  const url=new URL(RANDOM_ORG);
  for(const [k,v] of Object.entries({num:count,min,max,col:1,base:10,format:'plain',rnd:'new'}))url.searchParams.set(k,String(v));
  const res=await fetch(url.toString(),{signal:AbortSignal.timeout(8000)});
  if(!res.ok)throw new Error(`random.org responded with ${res.status}`);
  const nums=(await res.text()).trim().split(/\s+/).map(Number);
  if(!validNumbers(nums,count,min,max))throw new Error('Unexpected response from random.org');
  return nums;
}
export function getCryptoRandomNumbers(count,sides){
  if(!Number.isSafeInteger(count)||count<1||count>10001||!Number.isSafeInteger(sides)||sides<1||sides>0xffffffff)throw new Error('Invalid draw dimensions');
  if(!globalThis.crypto?.getRandomValues)throw new Error('Web Crypto is unavailable');
  const values=[]; const range=0x100000000; const limit=Math.floor(range/sides)*sides;
  while(values.length<count){const batch=globalThis.crypto.getRandomValues(new Uint32Array(Math.max(8,count-values.length)));for(const v of batch){if(v>=limit)continue;values.push(v%sides+1);if(values.length===count)break;}}
  return values;
}
export function createRandomNumberSource(){ let source='randomorg'; return {
  async getRandomNumbers(count,sides){try{return await fetchFromRandomOrg(count,1,sides);}catch{source='crypto';return getCryptoRandomNumbers(count,sides);}}, getSource:()=>source,
};}
export function analyzeFormulas(formulas){ const firstTokens=formulas[0]?.tokens??[],diceTokens=firstTokens.filter(t=>t.type==='dice'),all=formulas.flatMap(x=>x.tokens).filter(t=>t.type==='dice');
  const th=t=>t.successThreshold!==undefined,rr=t=>t.rerollAtOrBelow!==undefined,ad=t=>th(t)||rr(t);
  return {firstTokens,diceTokens,totalDiceCount:diceTokens.reduce((sum,t)=>sum+Math.abs(t.count),0),hasModifiers:firstTokens.some(t=>t.type==='modifier'),hasInlineAdvanced:all.some(ad),hasInlineThreshold:all.some(th),hasInlineReroll:all.some(rr),firstHasInlineAdvanced:diceTokens.some(ad),firstHasInlineThreshold:diceTokens.some(th)};
}
export function createCore(wasm){
  const parseFormula=input=>{if(typeof input!=='string')return [];try{return wasm.parse_tokens(input);}catch{return[];}};
  const parseRollRequest=input=>{try{return typeof input==='string'?wasm.parse_request(input):null;}catch{return null;}};
  const parseFormulaInput=input=>{if(typeof input!=='string')return[];const list=input.split(';').map(x=>({formula:x.trim(),tokens:parseFormula(x)}));return list.every(x=>x.tokens.length)?list:[];};
  const describeFormula=tokens=>wasm.describe_tokens(tokens);
  const describeFormulaInput=formulas=>formulas.map(e=>describeFormula(e.tokens)).join('  ;  ');
  const describeRollRequest=request=>`${request.repeatCount>1?`${request.repeatCount}x `:''}${describeFormulaInput(request.formulas)}`;
  const checked=(input,mode,limits)=>{if(typeof input!=='string'||!input.trim())throw new RollValidationError('Formula is required.');try{return wasm.validate_roll(input,normalizeRollMode(mode),resolveLimits(limits));}catch(e){throw new RollValidationError(String(e));}};
  const parseAndValidateRollRequest=(input,limits={})=>checked(input,{},limits);
  const validateRollRequest=(request,limits={})=>{try{return wasm.validate_parsed(request,resolveLimits(limits));}catch(e){throw new RollValidationError(String(e));}};
  const evaluateTokens=async(tokens,opts)=>{
    if(typeof opts?.drawNumbers!=='function')throw new TypeError('evaluateTokens requires a drawNumbers option');
    try{return await wasm.evaluate(tokens,normalizeRollMode(opts),opts.drawNumbers);}catch(e){throw new Error(String(e));}
  };
  async function executeRollWithSource(input,mode={},limits={},providerFactory){
    const normalized=normalizeRollMode(mode),resolved=resolveLimits(limits);
    checked(input,normalized,resolved);
    const providers=new Map(),sources=new Map();
    const result=await wasm.execute(input,normalized,resolved,async(index,count,sides)=>{
      if(!providers.has(index))providers.set(index,providerFactory(index));
      const batch=await providers.get(index)(count,sides);
      if(!batch||!validNumbers(batch.numbers,count,1,sides))throw new Error('Random provider returned invalid dice');
      if(batch.source!==undefined){if(!['crypto','randomorg'].includes(batch.source))throw new Error('Unknown source');if(sources.get(index)!=='crypto')sources.set(index,batch.source);}
      return batch.numbers;
    });
    for(const [i,execution] of result.executions.entries())if(sources.has(i))execution.result.randomSource=sources.get(i);
    return result;
  }
  const executeRoll=(input,mode={},limits={})=>executeRollWithSource(input,mode,limits,()=>{const r=createRandomNumberSource();return async(count,sides)=>({numbers:await r.getRandomNumbers(count,sides),source:r.getSource()});});
  return {parseFormula,parseFormulaInput,parseRollRequest,describeFormula,describeFormulaInput,describeRollRequest,parseAndValidateRollRequest,validateRollRequest,evaluateTokens,executeRoll,executeRollWithSource};
}
