# Turns results/raw-*.jsonl into results/summary.tsv. Medians. core_only = compile, instantiate, first decision, new core, first snapshot.
import json,glob,statistics as st,os
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','results'))
g={}
for f in sorted(glob.glob('raw-*.jsonl')):
    for l in open(f):
        r=json.loads(l); g.setdefault((r['label'],r['build'],r['mode'],r['rate'],r.get('flags','')),[]).append(r)
base={}
out=['label\tbuild\tmode\trate\tflags\truns\tfailed\tcold_total_p50\tcold_total_max\tcore_only_p50\tcompile_p50\tfirst_decide_p50\tcalib_p50\tmem_start\tmem_workload\terror']
for k,v in g.items():
    ok=[r for r in v if r.get('cold_total_ms') is not None]
    m=lambda a:f'{st.median(a):.1f}' if a else ''
    core=[sum(r['steps'].get(s,0) for s in ['compile_ms','instantiate_ms','first_call_ms','first_decide_ms','core_new_ms','first_snapshot_ms']) for r in ok]
    w=[r for r in ok if r.get('mem_after_workload')]
    errs=[r.get('error') or r.get('fatal') for r in v if r.get('error') or r.get('fatal')]
    out.append('\t'.join(map(str,[*k,len(v),len(v)-len(ok),m([r['cold_total_ms'] for r in ok]),f"{max(r['cold_total_ms'] for r in ok):.1f}" if ok else '',m(core),m([r['steps'].get('compile_ms',0) for r in ok]),m([r['steps'].get('first_decide_ms',0) for r in ok]),m([r['calib'] for r in ok]),ok[0].get('mem_after_start') if ok else '',w[0].get('mem_after_workload') if w else '',(errs[0] or '')[:80] if errs else ''])))
open('summary.tsv','w').write('\n'.join(out)+'\n')
