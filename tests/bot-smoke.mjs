// Run inside the independent pinned Rollz checkout after replacing @rollz/core with this build.
import assert from 'node:assert/strict';
import {executeRollWithSource,RollValidationError} from '@rollz/core';
import {buildRollEmbed} from './packages/discord-bot/dist/format.js';
const batch=await executeRollWithSource('1d20+2;1d4',{advantageMode:'advantage'},{},i=>async()=>({numbers:i===0?[4,17]:[3],source:'crypto'}));
assert.deepEqual(batch.executions.map(x=>x.result.total),[19,3]);
const serialized=JSON.stringify(buildRollEmbed(batch,'QA','Fictional tester').toJSON());
assert.match(serialized,/19/);assert.match(serialized,/source aléatoire de secours/);assert.match(serialized,/gardé \(avantage\)/);
await assert.rejects(executeRollWithSource('101d6',{}, {},()=>async()=>{throw Error('must not draw');}),RollValidationError);
console.log('PASS unchanged Discord bot embed and limits (no connection to Discord)');
