# Prints function count and the largest function bodies in a .wasm file.
import sys
def leb(b,i):
    r=s=0
    while True:
        x=b[i]; i+=1; r|=(x&127)<<s; s+=7
        if not x&128: return r,i
for f in sys.argv[1:]:
    b=open(f,'rb').read(); i=8; sizes=[]
    while i<len(b):
        sid=b[i]; n,j=leb(b,i+1); end=j+n
        if sid==10:
            c,j=leb(b,j)
            for _ in range(c):
                z,j=leb(b,j); sizes.append(z); j+=z
        i=end
    sizes.sort(reverse=True)
    print(f, 'funcs',len(sizes),'code',sum(sizes),'top',sizes[:6])
