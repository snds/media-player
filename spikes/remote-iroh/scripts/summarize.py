#!/usr/bin/env python3
import json,sys
for l in open(sys.argv[1]):
    r=json.loads(l)
    if 'failed' in r: print("FAILED",r); continue
    d=[f"{x['mb']}MB {x['mbit_s']}Mbit/s {x['path_after'][:14]}" for x in r['downloads']]
    print(f"{r['label']:34} bind {r['bind_ms']:>4} online {str(r['online_ms']):>5} conn {r['connect_ms']:>5} direct {str(r['direct_ms']):>5} first {r['first_path'][:12]:12} final {r['final_path'][:12]:12} ping {r['ping_ms_median'] and round(r['ping_ms_median'],1)} {d}")
