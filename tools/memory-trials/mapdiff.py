import json,sys,collections
A,B=[json.load(open(f)) for f in sys.argv[1:3]]
def show(x,t):
    g=collections.defaultdict(lambda:[0,0])
    for b,(s,ty,p) in x.items():
        k=('private' if ty==0x20000 else 'mapped',hex(p),'%8.2f MB'%(s/2**20) if s>=65536 else 'small'); g[k][0]+=s; g[k][1]+=1
    print(t,sum(v[0] for v in g.values())>>20,'MB'); 
    for k,v in sorted(g.items(),key=lambda i:-i[1][0])[:14]: print('   ',*k,'x',v[1],'=',v[0]>>20,'MB')
show(B,'all at the end'); show({b:e for b,e in B.items() if b not in A},'new'); show({b:e for b,e in A.items() if b not in B},'gone')
g=[(B[b][0]-A[b][0],b,B[b]) for b in B if b in A and B[b][0]!=A[b][0]]; print('grown inside',sum(x[0] for x in g)>>20,'MB',sorted(g,reverse=True)[:8])
