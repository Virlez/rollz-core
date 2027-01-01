#!/usr/bin/env python3
"""Fail closed on incomplete campaigns and unexplained surviving mutants.
Equivalent survivors remain in raw score; they are never excluded from generation.
"""
import argparse
import collections
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]

def native_results(data,expected):
    report=data['outcomes'];baseline=[x for x in report if 'Mutant' not in x['scenario']]
    if len(baseline)!=1 or baseline[0]['summary']!='Success':raise ValueError('native baseline missing or failing')
    mapping={'CaughtMutant':'caught','MissedMutant':'missed','Timeout':'timeout','Unviable':'unviable'}
    rows=[(x['scenario']['Mutant']['name'],mapping.get(x['summary'],'infrastructure_error')) for x in report if 'Mutant' in x['scenario']]
    if data['total_mutants']!=expected:raise ValueError('native reported total differs from enumeration')
    for key in ('caught','missed','timeout','unviable'):
        if data.get(key)!=sum(status==key for _,status in rows):raise ValueError(f'native aggregate mismatch: {key}')
    return rows

def js_results(data):
    mapping={'Killed':'caught','Timeout':'timeout','Survived':'missed','NoCoverage':'no_coverage','CompileError':'unviable'}
    rows=[]
    for path,entry in data['files'].items():
        for m in entry['mutants']:
            pos=m['location']['start'];name=f"{path}#{m['id']}:{pos['line']}:{pos['column']} {m['mutatorName']} -> {m['replacement']}"
            rows.append((name,mapping.get(m['status'],'infrastructure_error')))
    return rows

def evaluate(rows,expected,waivers,minimum,allow_empty=False):
    if len(rows)!=expected or len({name for name,_ in rows})!=expected:raise ValueError('campaign incomplete or duplicate identities')
    if expected==0 and not allow_empty:raise ValueError('unexpected empty campaign')
    counts=collections.Counter(status for _,status in rows)
    unclassified=[name for name,status in rows if status not in {'caught','timeout','missed','unviable','no_coverage'}]
    unexplained=[name for name,status in rows if status in ('missed','no_coverage') and not waivers.get(name)]
    viable=expected-counts['unviable']; detected=counts['caught']+counts['timeout']
    score=round(100*detected/viable,2) if viable else None
    caught_score=round(100*counts['caught']/viable,2) if viable else None
    if viable==0 and expected!=0:raise ValueError('all candidates unviable')
    ok=not unclassified and not unexplained and (score is None or score>=minimum)
    return {'expected':expected,'counts':dict(counts),'raw_mutation_score':score,'assertion_kill_score':caught_score,'unexplained_survivors':unexplained,'infrastructure_errors':unclassified,'explained_survivors':[{'name':name,'reason':waivers[name]} for name,status in rows if status in ('missed','no_coverage') and waivers.get(name)],'passed':ok}

def main():
    p=argparse.ArgumentParser();p.add_argument('kind',choices=['native','js','browser','wasm','entrypoints']);p.add_argument('report',type=Path);p.add_argument('--expected',type=int);p.add_argument('--minimum',type=float,default=95);p.add_argument('--output',type=Path);a=p.parse_args()
    data=json.loads(a.report.read_text());waivers=json.loads((ROOT/'tests/mutation-equivalents.json').read_text()).get(a.kind,{})
    if a.kind=='native':
        if a.expected is None:raise SystemExit('native requires --expected from cargo mutants --list')
        rows=native_results(data,a.expected)
    elif a.kind in ('js','browser'):rows=js_results(data)
    else:rows=[(x['name'],x['status']) for x in data]
    expected=a.expected if a.expected is not None else len(rows)
    summary=evaluate(rows,expected,waivers,a.minimum,allow_empty=a.kind=='browser')
    print(json.dumps(summary,indent=2,ensure_ascii=False))
    if a.output:a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_text(json.dumps(summary,indent=2,ensure_ascii=False)+'\n')
    if not summary['passed']:raise SystemExit(2)
if __name__=='__main__':main()
