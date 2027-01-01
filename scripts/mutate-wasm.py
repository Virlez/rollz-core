#!/usr/bin/env python3
"""Execute every cargo-mutants candidate in the wasm-only Rust boundary using real WASM.
Native cargo test cannot exercise cfg(target_arch = "wasm32"). This runner uses the
same mutation generator, isolated source copy, and Node WASM parity tests instead.
"""
import argparse
import json
import os
import pathlib
import shutil
import subprocess
import tempfile
import time

ROOT=pathlib.Path(__file__).resolve().parents[1]

def run(cmd,cwd,timeout):
    start=time.monotonic()
    try:
        result=subprocess.run(cmd,cwd=cwd,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=timeout,errors="replace")
        return result.returncode,result.stdout,time.monotonic()-start
    except subprocess.TimeoutExpired as e:
        out=e.stdout or b""
        return None,(out.decode(errors="replace") if isinstance(out,bytes) else out),time.monotonic()-start

def main():
    cli=argparse.ArgumentParser();cli.add_argument('--output',default='mutation-reports/wasm');cli.add_argument('--list-only',action='store_true');args=cli.parse_args()
    output=pathlib.Path(args.output).resolve();output.mkdir(parents=True,exist_ok=True)
    code,raw,_=run(['cargo','mutants','--no-config','--all-features','--file','src/wasm.rs','--list','--json'],ROOT,120)
    if code!=0: raise SystemExit(raw)
    mutants=json.loads(raw);(output/'mutants.json').write_text(json.dumps(mutants,indent=2))
    print(f'{len(mutants)} WASM-only candidates',flush=True)
    if not mutants:raise SystemExit('No WASM mutants generated; inspect source discovery')
    if args.list_only:return
    outcomes=[]
    with tempfile.TemporaryDirectory(prefix='rollz-wasm-mutations-') as tmp:
        work=pathlib.Path(tmp)/'repo'
        shutil.copytree(ROOT,work,ignore=shutil.ignore_patterns('.git','target','pkg','node_modules','.stryker-tmp','mutation-reports','mutants.out','reports','test-results','__pycache__'))
        original=(work/'src/wasm.rs').read_bytes()
        env_matrix=os.environ.get('ROLLZ_MATRIX')
        if env_matrix:
            # Child runs retain absolute matrix path, even if the caller used a relative path.
            matrix=pathlib.Path(env_matrix)
            if not matrix.is_absolute():matrix=(ROOT/matrix).resolve()
            os.environ['ROLLZ_MATRIX']=str(matrix)
        os.environ.setdefault('CARGO_PROFILE_DEV_DEBUG','0')
        def check(name):
            commands=[('build',['cargo','build','--locked','--target','wasm32-unknown-unknown'],180),
                      ('bindgen',['wasm-bindgen','--target','web','--out-dir','pkg','--out-name','rollz_core','target/wasm32-unknown-unknown/debug/rollz_core.wasm'],60),
                      ('test',['node','tests/wasm-parity.mjs'],30)]
            log=[]
            for phase,command,timeout in commands:
                code,text,seconds=run(command,work,timeout);log.append(f'{phase}: {code}, {seconds:.2f}s\n{text}')
                if code!=0:
                    (output/f'{name}.log').write_text('\n'.join(log))
                    if code is None:return 'timeout' if phase=='test' else 'infrastructure_error'
                    if phase=='build':return 'unviable' if ('error[E' in text or 'could not compile `rollz-core`' in text) else 'infrastructure_error'
                    if phase=='bindgen':return 'infrastructure_error'
                    return 'caught'
            (output/f'{name}.log').write_text('\n'.join(log));return 'missed'
        baseline=check('baseline')
        if baseline!='missed':raise SystemExit(f'Unmodified baseline did not pass: {baseline}; see baseline.log')
        for i,mutant in enumerate(mutants,1):
            path=work/'src/wasm.rs';path.write_bytes(original)
            patch=subprocess.run(['patch','--batch','--silent',str(path)],input=mutant['diff'],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,cwd=work)
            if patch.returncode:
                print(patch.stdout);raise SystemExit(f'Patch failed for {mutant["name"]}')
            status=check(str(i));outcomes.append({'id':i,'name':mutant['name'],'status':status})
            (output/'outcomes.json').write_text(json.dumps(outcomes,indent=2)+'\n')
            print(f'{i}/{len(mutants)} {status}: {mutant["name"]}',flush=True)
        (work/'src/wasm.rs').write_bytes(original)
    counts={status:sum(x['status']==status for x in outcomes) for status in sorted({x['status'] for x in outcomes})}
    print(json.dumps(counts),flush=True)
    if any(x['status'] in {'missed','infrastructure_error'} for x in outcomes):raise SystemExit(2)
if __name__=='__main__':main()
