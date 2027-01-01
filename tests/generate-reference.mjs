// Snapshot the independently maintained Rollz PWA at the pinned revision in docs/PORTING.md.
import { resolve } from 'node:path';
import { writeFile, readFile } from 'node:fs/promises';
const root = resolve(process.argv[2] ?? '../rollz-reference');
const loadModule = async path => import('data:text/javascript;base64,'+(await readFile(resolve(root,path))).toString('base64'));
const parser = await loadModule('app/js/parser.js');
const {evaluateTokens} = await loadModule('app/js/engine.js');
const specs = [
 ['1d6+4',{},[3]], ['1d20-5',{},[15]], ['2d6+1d4',{},[2,3,4]],
 ['2+2d6-1d6+1d4-3',{},[2,1,6,4]], ['1+2d6-1d6',{advantageMode:'advantage'},[2,5,3,1]],
 ['1+2d6-1d6',{advantageMode:'disadvantage'},[2,5,3,1]], ['-1d6',{advantageMode:'advantage'},[2,6]],
 ['4d6R1>=4',{},[1,4,6,2,5]], ['4d6R2>=4+2',{},[1,2,4,6,2,5]],
 ['-2d6>=4+1d4+1',{},[4,3,3]], ['-2d6R2',{},[3,6]], ['1d6>=10',{},[6]],
 ['2+2d6+1d4+1',{successMode:true},[2,3]], ['2+2d6+1d4+1',{successMode:true},[1,3]],
 ['2+2d6+1d4+1',{successMode:true},[2,4,1,6]], ['3d6',{successMode:true},[2,4,6,1,3,2]],
 ['2x d20+6;1d10',{advantageMode:'advantage'},[4,17,7,3,13,9]],
 ['2x 2d6;1d4R1',{successMode:true},[2,3,1,4,2,4,6,2,3]],
 [' 2X d20 + 6 ; -2D6>=4r1-3 ',{},[4,1,4,6,17,2,3]],
 ['1d1',{},[1]], ['+d6+2-3-2d4',{},[2,4,4]], ['1d6R6',{},[6,1]],
 ['1d6;2d6>=4',{advantageMode:'advantage'},[4,5,2,6]],
 ['2x1d6;1d8',{advantageMode:'disadvantage'},[5,3,7,6,2,8]],
 ['1d6R1R2',{},[]],['0d6',{},[]],['1d0',{},[]],['1d6R0',{},[]],['1d6R7',{},[]],['1d6>=0',{},[]],['1d6>=2>=3',{},[]],[';1d6',{},[]],['1d6;',{},[]],['1d6;;1d4',{},[]],['0x1d6',{},[]],['2x',{},[]],['foo1d6',{},[]],['4',{},[]],['1d6+2x1d4',{},[]],['2x1d6\n+2',{},[]],['1d6R1',{advantageMode:'advantage'},[]]
];
const fixtures=[];
for(const [input,mode,values] of specs){
 const request=parser.parseRollRequest(input), normalized=parser.normalizeRollMode(mode); const draws=[]; const executions=[]; let cursor=0;
 let invalid=!request|| (parser.analyzeFormulas(request.formulas).firstHasInlineAdvanced&&(normalized.successMode||normalized.advantageMode!=='none'));
 if(!invalid){for(let i=0;i<request.repeatCount;i++)for(const [index,formula] of request.formulas.entries()){
  const result=await evaluateTokens(formula.tokens,{advantageMode:index===0?normalized.advantageMode:'none',successMode:index===0?normalized.successMode:false,drawNumbers:async(count,sides)=>{const numbers=values.slice(cursor,cursor+count);cursor+=count; if(numbers.length!==count||numbers.some(x=>x<1||x>sides))throw Error(`Invalid fixture ${input}: ${numbers} for ${count}d${sides}`);draws.push({count,sides,numbers});return numbers;}}); executions.push({formula:formula.formula,result});
 }if(cursor!==values.length)throw Error(`Unused fixture ${input}: ${cursor}/${values.length}`);}
 fixtures.push({input,mode,draws,expected:invalid?null:{input,request,mode:normalized,executions}});
}
await writeFile(new URL('./reference.json',import.meta.url),'[\n'+fixtures.map(f=>'  '+JSON.stringify(f)).join(',\n')+'\n]\n');
