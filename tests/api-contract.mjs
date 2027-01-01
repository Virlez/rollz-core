// Independent public API assertions, shared between Node/Chromium and mutation campaigns.
const sorted = x => Array.isArray(x)?x.map(sorted):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,sorted(x[k])])):x;
const equal=(a,b,label)=>{if(JSON.stringify(sorted(a))!==JSON.stringify(sorted(b)))throw Error(`${label}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);};
const check=(condition,label)=>{if(!condition)throw Error(label);};
async function rejects(fn,pattern,label){ let error;try{await fn();}catch(e){error=e;}check(error!==undefined,`${label}: did not reject`);if(pattern)check(pattern.test(String(error)),`${label}: wrong error ${error}`);return error; }
export async function runApiContract(core,raw){
  equal([core.MAX_FAVORITES,core.DEFAULT_MAX_REPEAT_COUNT,core.DEFAULT_MAX_FORMULAS_PER_REQUEST,core.DEFAULT_MAX_DICE_PER_FORMULA,core.DEFAULT_MAX_INPUT_LENGTH],[30,20,10,100,500],'constants');
  equal(core.RANDOM_ORG,'https://www.random.org/integers/','origin');
  for(const [input,expected] of [[undefined,{advantageMode:'none',successMode:false}],[null,{advantageMode:'none',successMode:false}],[{advantageMode:'advantage'},{advantageMode:'advantage',successMode:false}],[{advantageMode:'disadvantage'},{advantageMode:'disadvantage',successMode:false}],[{advantageMode:'advantage',successMode:true},{advantageMode:'none',successMode:true}],[{advantageMode:'invalid'},{advantageMode:'none',successMode:false}]])equal(core.normalizeRollMode(input),expected,'mode');
  equal(core.resolveLimits(),{maxRepeatCount:20,maxFormulasPerRequest:10,maxDicePerFormula:100,maxInputLength:500},'default limits');
  equal(core.resolveLimits({maxRepeatCount:2,maxFormulasPerRequest:3,maxDicePerFormula:4,maxInputLength:5}),{maxRepeatCount:2,maxFormulasPerRequest:3,maxDicePerFormula:4,maxInputLength:5},'overrides');
  for(const n of [0,-1,1.2,NaN,Infinity,'2'])await rejects(()=>core.resolveLimits({maxRepeatCount:n}),/Invalid maxRepeatCount/,'bad limits');
  equal(core.parseFormula('d6 R2>=4 + 3'),[{type:'dice',count:1,sides:6,raw:'d6R2>=4',rerollAtOrBelow:2,successThreshold:4},{type:'modifier',value:3,raw:'+3'}],'token parsing');
  for(const f of ['0d6','1d0','1d6>=0','1d6R1R2','1d6;1d4','bad',null,7])equal(core.parseFormula(f),[],'invalid token parse');
  for(const f of ['','1d6;','1d6;;1d4',null,7])equal(core.parseFormulaInput(f),[],'invalid formula input');
  const parsed=core.parseFormulaInput(' 1d6 + 2 ; -1d4R1 ');equal(parsed,[{formula:'1d6 + 2',tokens:core.parseFormula('1d6 + 2')},{formula:'-1d4R1',tokens:core.parseFormula('-1d4R1')}],'formula input');
  equal(core.parseRollRequest('2x 1d6 + 2 ; -1d4R1'),{repeatCount:2,formulas:parsed},'request parsing');
  for(const f of [null,7,'bad'])equal(core.parseRollRequest(f),null,'invalid request');
  let abiCalls=0;const guarded=core.createCore({parse_tokens:()=>{abiCalls++;return [];},parse_request:()=>{abiCalls++;return null;}});
  equal(guarded.parseFormula(7),[],'non-text parse must not cross WASM ABI');equal(guarded.parseRollRequest(null),null,'non-text request must not cross WASM ABI');equal(abiCalls,0,'no ABI calls for invalid runtime type');
  equal(core.describeFormula(core.parseFormula('+1d6+2-3-2d4')),'1d6  + 2  − 3  − 2d4','describe');
  equal(core.describeFormula(core.parseFormula('+2+1d6')),'+ 2  + 1d6','first modifier');
  equal(core.describeFormula(core.parseFormula('-2+d6')),'− 2  + d6','negative modifier');
  equal(core.describeFormulaInput(parsed),'1d6  + 2  ;  − 1d4R1','describe formulas');
  equal(core.describeRollRequest({repeatCount:2,formulas:parsed}),'2x 1d6  + 2  ;  − 1d4R1','describe request');
  equal(core.describeRollRequest({repeatCount:1,formulas:parsed}),'1d6  + 2  ;  − 1d4R1','describe no repeat');
  const first=core.parseFormulaInput('2d6-1d4+3;1d8R2>=5');
  equal(core.analyzeFormulas(first),{firstTokens:first[0].tokens,diceTokens:first[0].tokens.slice(0,2),totalDiceCount:3,hasModifiers:true,hasInlineAdvanced:true,hasInlineThreshold:true,hasInlineReroll:true,firstHasInlineAdvanced:false,firstHasInlineThreshold:false},'analysis split');
  const malformedModifier={type:'modifier',value:1,raw:'+1',successThreshold:3,rerollAtOrBelow:2};
  const malformed=core.analyzeFormulas([{formula:'+1',tokens:[malformedModifier]}]);check(!malformed.hasInlineAdvanced&&!malformed.hasInlineReroll&&!malformed.hasInlineThreshold,'modifier cannot carry inline dice flags');
  equal(core.analyzeFormulas([]),{firstTokens:[],diceTokens:[],totalDiceCount:0,hasModifiers:false,hasInlineAdvanced:false,hasInlineThreshold:false,hasInlineReroll:false,firstHasInlineAdvanced:false,firstHasInlineThreshold:false},'analysis empty');
  for(const [formula,a,t,r] of [['1d6',false,false,false],['1d6R1',true,false,true],['1d6>=4',true,true,false],['1d6R1>=4',true,true,true]]){
    const fs=core.parseFormulaInput(formula);equal(core.analyzeFormulas(fs),{firstTokens:fs[0].tokens,diceTokens:fs[0].tokens,totalDiceCount:1,hasModifiers:false,hasInlineAdvanced:a,hasInlineThreshold:t,hasInlineReroll:r,firstHasInlineAdvanced:a,firstHasInlineThreshold:t},'analysis flags');
  }
  equal(core.parseAndValidateRollRequest('2x1d6',{maxRepeatCount:2}),{repeatCount:2,formulas:core.parseFormulaInput('1d6')},'exact repeat limit');
  for(const args of [[undefined,{}],[' ',{}],['bad',{}],['3x1d6',{maxRepeatCount:2}],['1d6;1d8',{maxFormulasPerRequest:1}]])check(await rejects(()=>core.parseAndValidateRollRequest(...args),null,'validation') instanceof core.RollValidationError,'validation error class');
  for(const input of [null,7,undefined,' '])check(await rejects(()=>core.executeRollWithSource(input,{}, {},()=>async()=>{throw Error('unexpected draw');}),/Formula is required/,'invalid runtime input') instanceof core.RollValidationError,'runtime validation');
  const request=core.parseRollRequest('1d6;1d8');equal(core.validateRollRequest(request),request,'validate parsed request');await rejects(()=>core.validateRollRequest(request,{maxFormulasPerRequest:1}),/Formula count/,'validate parsed limits');
  const result=await core.evaluateTokens(core.parseFormula('1d6+3'),{drawNumbers:(c,s)=>{equal([c,s],[1,6],'draw count');return [4];}});
  equal(result.total,7,'direct evaluate');
  equal((await core.evaluateTokens(core.parseFormula('1d6'),{drawNumbers:async()=>[4],advantageMode:'invalid'})).advantageMode,'none','direct evaluate mode');
  for(const options of [{},null,undefined])await rejects(()=>core.evaluateTokens(core.parseFormula('1d6'),options),/requires a drawNumbers/,'missing RNG');
  await rejects(()=>core.evaluateTokens(core.parseFormula('1d6'),{drawNumbers:async()=>{throw Error('entropy unavailable');}}),/entropy unavailable/,'provider error');
  for(const f of [()=>async()=>null,()=>async()=>({numbers:[]}),()=>async()=>({numbers:[2],source:'unknown'})])await rejects(()=>core.executeRollWithSource('1d6',{}, {},f),/invalid dice|Unknown source/,'provider validation');
  let factories=0,callsForFormula=0;const mixed=await core.executeRollWithSource('1d6R1;1d4',{}, {},index=>{factories++;return async()=>({numbers:index===0?[++callsForFormula===1?1:4]:[3],source:index===0&&callsForFormula===1?'crypto':'randomorg'});});
  equal(factories,2,'one source factory per execution');equal(mixed.executions.map(e=>e.result.randomSource),['crypto','randomorg'],'crypto provenance persists inside a formula');
  const unlabeled=await core.executeRollWithSource('1d6',{}, {},()=>async()=>({numbers:[2]}));check(!Object.hasOwn(unlabeled.executions[0].result,'randomSource'),'unlabelled provider must not claim a source property');
  // Direct Rust WASM ABI, bypass the adapter's redundant validation deliberately.
  const token=raw.parse_tokens('1d6+3');equal(token,core.parseFormula('1d6+3'),'raw parser');
  equal(raw.parse_request('2x1d6'),core.parseRollRequest('2x1d6'),'raw request');
  equal(raw.describe_tokens(token),'1d6  + 3','raw describe');
  equal(raw.validate_parsed(request,core.resolveLimits()),request,'raw validate');
  await rejects(()=>raw.parse_tokens('bad'),/Formula is not recognized/,'raw parser error');
  await rejects(()=>raw.validate_roll('2d6',core.normalizeRollMode(),core.resolveLimits({maxDicePerFormula:1})),/Dice count/,'raw validation error');
  for(const value of [1.5,NaN,Infinity,-1,0,4294967296])await rejects(()=>raw.evaluate(raw.parse_tokens('1d4294967295'),core.normalizeRollMode(),()=>[value]),/invalid dice/,'raw rejects bad number');
  await rejects(()=>raw.evaluate(token,core.normalizeRollMode(),()=>Promise.reject('plain rejection')),/plain rejection/,'raw rejection message');
  await rejects(()=>raw.evaluate(token,core.normalizeRollMode(),()=>Promise.reject({})),/Random provider failed/,'raw generic rejection');
  equal((await raw.evaluate(token,core.normalizeRollMode(),()=>[4])).total,7,'raw evaluator');
  // Deterministic OS/Web Crypto word queue exposes rejection-sampling boundary.
  const crypto=globalThis.crypto;const original=crypto.getRandomValues;
  try{
    let cursor=0;let sizes=[];let words=[4294967292,4294967295,0,5,6,0,0,0];
    Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:array=>{sizes.push(array.length);if(cursor>=words.length)throw Error('entropy exhausted');for(let i=0;i<array.length;i++)array[i]=words[cursor++]??0;return array;}});
    equal(core.getCryptoRandomNumbers(3,6),[1,6,1],'rejection sampling');equal(sizes,[8],'minimum crypto batch size');
    cursor=0;sizes=[];words=[...Array(8).fill(4294967295),...Array(12).fill(0),...Array(8).fill(1)];equal(core.getCryptoRandomNumbers(20,6),[...Array(12).fill(1),...Array(8).fill(2)],'multi-batch rejection');equal(sizes,[20,8],'request only missing crypto words');
    cursor=0;sizes=[];words=Array(10001).fill(0);equal(core.getCryptoRandomNumbers(10001,1).length,10001,'inclusive crypto count');
    cursor=0;sizes=[];words=[0,0,0,0,0,0,0,0];equal(core.getCryptoRandomNumbers(1,0xffffffff),[1],'inclusive crypto sides');
    cursor=0;words=[4294967295,0,0,0,0,0,0,0];equal(core.getCryptoRandomNumbers(2,2),[2,1],'full 32-bit space');
    for(const [count,sides] of [[0,6],[-1,6],[1.5,6],[10002,6],[1,0],[1,-1],[1,0x100000000],[1,2.5]])await rejects(()=>core.getCryptoRandomNumbers(count,sides),/Invalid draw dimensions/,'invalid crypto dims');
  }finally{Object.defineProperty(crypto,'getRandomValues',{configurable:true,value:original});}
  const cryptoDescriptor=Object.getOwnPropertyDescriptor(globalThis,'crypto');
  try{Object.defineProperty(globalThis,'crypto',{configurable:true,value:undefined});await rejects(()=>core.getCryptoRandomNumbers(1,6),/Web Crypto is unavailable/,'missing platform crypto');}
  finally{if(cryptoDescriptor)Object.defineProperty(globalThis,'crypto',cryptoDescriptor);else delete globalThis.crypto;}
  const fetch=globalThis.fetch;
  try{
    let calls=0;globalThis.fetch=async (url,options)=>{calls++;const u=new URL(url);equal(u.pathname,'/integers/','integer endpoint');equal(Object.fromEntries(u.searchParams),{num:'2',min:'1',max:'6',col:'1',base:'10',format:'plain',rnd:'new'},'HTTP params');check(options.signal instanceof AbortSignal,'timeout signal');return new Response('3 \t\n  5\n');};
    equal(await core.fetchFromRandomOrg(2,1,6),[3,5],'HTTP success');equal(calls,1,'calls');
    for(const dims of [[0,1,6],[10002,1,6],[1,0,6],[1,7,6],[1,1,4294967296],[1.5,1,6],[1,1,6.1]])await rejects(()=>core.fetchFromRandomOrg(...dims),/Invalid draw dimensions/,'HTTP dimensions');
    equal(calls,1,'invalid dims do not call HTTP');
    globalThis.fetch=async()=>new Response('1\n'.repeat(10000));equal((await core.fetchFromRandomOrg(10000,1,1_000_000_000)).length,10000,'inclusive provider limits');
    globalThis.fetch=async()=>new Response('6');equal(await core.fetchFromRandomOrg(1,6,6),[6],'same minimum and maximum');
    for(const dims of [[10001,1,6],[1,1,1_000_000_001]])await rejects(()=>core.fetchFromRandomOrg(...dims),/Invalid draw dimensions/,'RANDOM.ORG documented upper limits');
    for(const text of ['3\n','1\n2\n3','0\n3','7\n3','3.5\n3','x\n3']){globalThis.fetch=async()=>new Response(text);await rejects(()=>core.fetchFromRandomOrg(2,1,6),/Unexpected response/,'HTTP malformed');}
    globalThis.fetch=async()=>new Response('error',{status:503});await rejects(()=>core.fetchFromRandomOrg(2,1,6),/503/,'HTTP error');
    const source=core.createRandomNumberSource();equal(source.getSource(),'randomorg','initial source');const nums=await source.getRandomNumbers(2,6);check(nums.length===2&&nums.every(x=>x>=1&&x<=6),'fallback range');equal(source.getSource(),'crypto','fallback source');
  }finally{globalThis.fetch=fetch;}
  return true;
}
