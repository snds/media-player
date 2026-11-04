#!/usr/bin/env python3
"""DS-050 step 2: pick 50 from the candidates by hand-reviewed index, download 500 px thumbnails to media/ and write the manifest.
Excluded on review: commercial posters marked public domain whose claim looks doubtful (Morbius, Smile, The Moment),
photos of posters in a station (their poster rights are unclear), magazine scans, pre-film adverts, and duplicates of a title."""
import json, os, sys, time, urllib.request, urllib.error
UA = 'media-player-spike/0.1 (https://github.com/snds; one-off private design research; low rate) python-urllib'
MODERN = [26,6,32,94,114,23,24,79,104,10,12,13,31,34,37,38,48,50,51,59,61,67,81,84,86,88,90,107,112,117]
OLDER = [0,2,11,14,19,27,29,35,40,47,52,54,56,57,58,66,68,125,28,110]
SPARE_M = [5]; SPARE_O = [7,111,16,36,63,89,69,95,30,113]
c = json.load(open('build/candidates.json'))['candidates']
os.makedirs('media/posters', exist_ok=True)
got, failed = [], []
def fetch(idx, era):
    x = c[idx]; ext = x['thumb'].rsplit('.', 1)[-1].lower(); name = f'{idx:03d}.{ext}'; out = 'media/posters/' + name
    if not (os.path.exists(out) and os.path.getsize(out) > 2000):
        for attempt in range(5):
            time.sleep(1.5)
            try:
                with urllib.request.urlopen(urllib.request.Request(x['thumb'], headers={'User-Agent': UA}), timeout=40) as r: body = r.read()
                open(out, 'wb').write(body); break
            except urllib.error.HTTPError as e:
                print('http', e.code, idx, file=sys.stderr); time.sleep(min(int(e.headers.get('Retry-After') or 20), 60))
            except Exception as e:
                print('err', e, idx, file=sys.stderr); time.sleep(5)
        else:
            failed.append(x['file']); return False
    got.append(dict(id=f'{idx:03d}', local=name, era=era, title=x['file'][5:].rsplit('.', 1)[0], date=x['date'], licence=x['licence'], licence_url=x['licence_url'], source_page=x['source_page'], thumbnail_url=x['thumb'], category=x['category'])); return True
for era, pool, spare, n in (('modern', MODERN, SPARE_M, 30), ('older', OLDER, SPARE_O, 20)):
    count = 0
    for i in pool + spare:
        if count == n: break
        count += fetch(i, era)
json.dump(dict(note='Images are not in git. Licence text is what Wikimedia Commons states for the file; not independently checked.', count=len(got), posters=got), open('results/manifest.json', 'w'), indent=1, ensure_ascii=False)
print(len(got), 'downloaded;', len(failed), 'failed', failed)
