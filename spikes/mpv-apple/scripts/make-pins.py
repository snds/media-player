#!/usr/bin/env python3
"""Turn MPVKit's published manifest for one tag into pins.tsv: LGPL product only, iOS and tvOS only.
Refuses anything with GPL or smbclient in its name. Usage: make-pins.py manifest.swift > pins.tsv"""
import re, sys
text = open(sys.argv[1]).read()
wanted = """Libmpv Libavcodec Libavdevice Libavfilter Libavformat Libavutil Libswresample Libswscale
Libssl Libcrypto Libass Libfreetype Libfribidi Libharfbuzz MoltenVK Libshaderc_combined lcms2 Libplacebo Libdovi
Libunibreak gmp nettle hogweed gnutls Libdav1d Libuavs3d Libuchardet Libbluray""".split()
found = dict((n,(u,c)) for n,u,c in re.findall(r'name: "([^"]+)",\s*url: "([^"]+)",\s*checksum: "([0-9a-f]{64})"', text))
for n in wanted:
    u,c = found[n]
    assert 'GPL' not in u.replace('LGPL','') and 'smb' not in u.lower(), u
    print(f"{n}\t{u}\t{c}")
