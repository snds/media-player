#!/usr/bin/env python3 -I
"""DS-050 step 1: find public-domain or openly licensed film posters on Wikimedia Commons, download, write the manifest.
Images go to media/ (ignored). Only source URL, licence and title go in results/manifest.json."""
import json, os, re, sys, time, urllib.parse, urllib.request, urllib.error, random
API = 'https://commons.wikimedia.org/w/api.php'
UA = 'media-player-spike/0.1 (https://github.com/snds; one-off private design research; low rate) python-urllib'
TARGET = int(sys.argv[1]) if len(sys.argv) > 1 else 60
random.seed(11)
OPEN = re.compile(r'^(public domain|pd\b|pd-|cc0|cc[ -]by([ -]sa)?[ -]?\d)', re.I)

CACHE = 'build/api-cache'; os.makedirs(CACHE, exist_ok=True)
def api(**kw):
    # One request every 2.5 seconds, cached on disk, and Retry-After honoured.
    import hashlib
    kw.update(format='json', formatversion='2')
    url = API + '?' + urllib.parse.urlencode(kw)
    key = os.path.join(CACHE, hashlib.sha1(url.encode()).hexdigest() + '.json')
    if os.path.exists(key): return json.load(open(key))
    for attempt in range(6):
        time.sleep(2.5)
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': UA}), timeout=40) as r:
                body = r.read()
            open(key, 'wb').write(body)
            return json.loads(body)
        except urllib.error.HTTPError as e:
            wait = int(e.headers.get('Retry-After') or 0) or 30 * (attempt + 1)
            print('wait', wait, e.code, file=sys.stderr); time.sleep(min(wait, 180))
        except Exception as e:
            print('retry', e, file=sys.stderr); time.sleep(15)
    raise SystemExit('api failed')

def members(cat, kind, limit=500):
    out, cont = [], {}
    while len(out) < limit:
        d = api(action='query', list='categorymembers', cmtitle=cat, cmtype=kind, cmlimit=min(200, limit), **cont)
        out += [m['title'] for m in d['query']['categorymembers']]
        if 'continue' not in d: break
        cont = {'cmcontinue': d['continue']['cmcontinue']}
        time.sleep(0.3)
    return out

# Sample widely: by decade from the 1910s on, plus featured posters and known open films.
cats = []
for decade in members('Category:Film posters by decade', 'subcat'):
    cats.append(decade)
    sub = members(decade, 'subcat', 30); random.shuffle(sub); cats += sub[:4]
cats += ['Category:Featured pictures of film posters', 'Category:Blender Foundation films', 'Category:Sintel', 'Category:Big Buck Bunny', 'Category:Tears of Steel', 'Category:Elephants Dream', 'Category:Spring (2019 film)', 'Category:Charge (2022 film)','Category:Agent 327: Operation Barbershop']
print(len(cats), 'categories', file=sys.stderr)
files = {}
for c in cats:
    fs = [f for f in members(c, 'file', 120) if re.search(r'\.(jpe?g|png)$', f, re.I)]
    random.shuffle(fs)
    for f in fs[:14]:
        files.setdefault(f, c)
    time.sleep(0.15)
names = list(files)
random.shuffle(names)
print(len(names), 'candidate files', file=sys.stderr)
chosen = []
rejects = {}
def reject(why): rejects[why] = rejects.get(why, 0) + 1
for i in range(0, len(names), 40):
    if len(chosen) >= TARGET * 2: break
    d = api(action='query', titles='|'.join(names[i:i + 40]), prop='imageinfo', iiprop='url|size|extmetadata', iiurlwidth='500', iiextmetadatafilter='LicenseShortName|License|Copyrighted|ObjectName|DateTimeOriginal|LicenseUrl|Artist')
    for p in d['query']['pages']:
        if not p.get('imageinfo'): reject('no info'); continue
        ii = p['imageinfo'][0]; m = ii.get('extmetadata', {})
        lic = m.get('LicenseShortName', {}).get('value', ''); 
        if not OPEN.match(lic.strip()): reject('licence not open: ' + lic[:30]); continue
        w, h = ii['width'], ii['height']
        if h <= 0 or not 0.5 <= w / h <= 0.82: reject('not poster shaped'); continue
        if w < 300: reject('too small'); continue
        title = re.sub(r'<[^>]+>', '', m.get('ObjectName', {}).get('value', p['title'])).strip()
        date = re.sub(r'<[^>]+>', '', m.get('DateTimeOriginal', {}).get('value', ''))[:40]
        chosen.append(dict(file=p['title'], title=title[:90], category=files[p['title']], licence=lic, licence_url=m.get('LicenseUrl', {}).get('value', ''), source_page=ii['descriptionurl'], image_url=ii['url'], thumb=ii.get('thumburl'), width=w, height=h, date=date))
    time.sleep(0.3)
print('open licence and poster shape:', len(chosen), file=sys.stderr)
json.dump(dict(rejects=rejects, candidates=chosen), open('build/candidates.json', 'w'), indent=1)
