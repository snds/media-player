#!/usr/bin/python3 -I
# usage: ppm-diff.py WITH.ppm WITHOUT.ppm - counts pixels changed by subtitles, and how many are ASS-red or ASS-green.
import sys
def read(p):
    b=open(p,'rb').read(); parts=b.split(b'\n',3); w,h=map(int,parts[1].split()); return w,h,parts[3]
w,h,a=read(sys.argv[1]); _,_,b=read(sys.argv[2])
ch=red=green=0; xs=[];ys=[]; fs=[0]*h
for i in range(0,len(a),3):
    if a[i:i+3]!=b[i:i+3]:
        ch+=1; r,g,bl=a[i],a[i+1],a[i+2]; y=(i//3)//w; x=(i//3)%w
        xs.append(x); ys.append(y)
        if r>180 and g<60 and bl<60: red+=1; fs[y]=max(fs[y],x)
        if g>180 and r<60 and bl<60: green+=1
print(f"changed_pixels={ch} pure_red={red} pure_green={green}")
if xs:
    print(f"bbox=x{min(xs)}-{max(xs)},y{min(ys)}-{max(ys)}")
    # rotation check: right-most red pixel per text band moves upward if \frz20 applied
    rows=[y for y in range(h) if fs[y]]
    if rows: print(f"red_rows={rows[0]}-{rows[-1]} rightmost_red_x_top={fs[rows[0]]} rightmost_red_x_bottom={fs[rows[-1]]}")
