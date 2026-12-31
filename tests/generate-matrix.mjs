// Deterministic differential matrix, independent oracle = pinned PWA, not Rust/TS.
import {readFile,writeFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import {execFileSync} from 'node:child_process';
const root=resolve(process.argv[2]??'../rollz-reference');
const expectedSha='aa3071a3a71f85a922eb43984670eabe24a3d211';
if(execFileSync('git',['rev-parse','HEAD'],{cwd:root,encoding:'utf8'}).trim()!==expectedSha)throw Error('Oracle revision mismatch');
const readPinned=async path=>import('data:text/javascript;base64,'+(await readFile(resolve(root,path))).toString('base64'));
const P=await readPinned('app/js/parser.js'), E=await readPinned('app/js/engine.js');
const forms=['d1','d4','2d6+3','-d20+12','+3+2d8-d4','3d6-2d6+1d4','d20+d20-2','1d100-20','1d6R1','2d6R6','3d10R2>=5','4d6>=4R1','-2d6>=3+4','1d4>=12','4d6R2+2d8','2d6>=5+1d4','5d6>=4-2d6>=1','1d1000000+1','+1d20+20','1d6-1d6','2D12r2','1d6R6>=6','4d2+1','2d20-7'];
const modes=[{}, {advantageMode:'advantage'}, {advantageMode:'disadvantage'}, {successMode:true}];
const patterns=[f=>f,f=>`2x ${f}`,f=>`${f};1d10`,f=>`3x ${f};2d6R1>=3`,f=>`${f};-1d4+1;2d8`,f=>`2X ${f} ; d1`];
let index=0;
const out=[];
for(const form of forms)for(const mode of modes)for(const expand of patterns){
  const input=expand(form);let seed=((++index*2654435761)>>>0)||1;
  const next=()=>{seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;return seed>>>0;};
  const request=P.parseRollRequest(input),normalized=P.normalizeRollMode(mode),draws=[],executions=[];
  const invalid=!request||(P.analyzeFormulas(request.formulas).firstHasInlineAdvanced&&(normalized.successMode||normalized.advantageMode!=='none'));
  if(!invalid)for(let repeat=0;repeat<request.repeatCount;repeat++)for(const [i,entry]of request.formulas.entries()){
    const result=await E.evaluateTokens(entry.tokens,{advantageMode:i===0?normalized.advantageMode:'none',successMode:i===0?normalized.successMode:false,
      drawNumbers:async(count,sides)=>{const numbers=Array.from({length:count},()=>next()%sides+1);draws.push({count,sides,numbers});return numbers;}});
    executions.push({formula:entry.formula,result});
  }
  out.push({input,mode,draws,expected:invalid?null:{input,request,mode:normalized,executions}});
}
await writeFile(new URL('./generated-matrix.json',import.meta.url),JSON.stringify(out));
console.log(`Generated ${out.length} differential cases from ${expectedSha.slice(0,8)}`);
