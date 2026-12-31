export async function runParity(core,fixtures){
  const equal=(a,b,label)=>{
    const norm=x=>Array.isArray(x)?x.map(norm):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,norm(x[k])])):x;
    if(JSON.stringify(norm(a))!==JSON.stringify(norm(b)))throw Error(`${label}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  for(const f of fixtures){let cursor=0;
    const provider=async(count,sides)=>{const d=f.draws[cursor++]; if(!d)throw Error('unexpected draw');equal([count,sides],[d.count,d.sides],f.input);return {numbers:d.numbers};};
    let actual,error;try{actual=await core.executeRollWithSource(f.input,f.mode,{},()=>provider);}catch(e){error=e;}
    if(f.expected===null){if(!(error instanceof core.RollValidationError))throw Error(`Expected validation error: ${f.input}: ${error}`);}
    else{if(error)throw error;equal(actual,f.expected,f.input);equal(cursor,f.draws.length,'draw count');}
  }
  // Source attribution per formula (not per request) follows PWA behavior.
  const batch=await core.executeRollWithSource('1d6;1d4',{}, {}, i=>async()=>({numbers:[2],source:i===0?'crypto':'randomorg'}));
  equal(batch.executions.map(x=>x.result.randomSource),['crypto','randomorg'],'source provenance');
  // If provider data is malformed, never invent a value.
  for(const invalid of [[],[0],[7],[1,2],[1.5]]){let failed=false;try{await core.executeRollWithSource('1d6',{}, {},()=>async()=>({numbers:invalid}));}catch{failed=true;}if(!failed)throw Error('invalid draw accepted');}
  // No request to RANDOM.ORG here: simulate an outage, check actual platform crypto fallback.
  const old=globalThis.fetch; globalThis.fetch=async()=>{throw Error('offline');};try{
    const batch=await core.executeRoll('6d6');
    equal(batch.executions[0].result.randomSource,'crypto','fallback');
    if(batch.executions[0].result.tokenResults[0].finalRolls.some(v=>!Number.isInteger(v)||v<1||v>6))throw Error('bad crypto sample');
  }finally{globalThis.fetch=old;}
  return fixtures.length;
}
