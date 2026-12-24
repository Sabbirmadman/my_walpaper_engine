# map.py PID OUT.json : all committed private blocks of a process, by allocation.
import ctypes as c, sys, json
from ctypes import wintypes as w
k=c.WinDLL('kernel32',use_last_error=True)
class M(c.Structure): _fields_=[('base',c.c_uint64),('alloc',c.c_uint64),('ap',w.DWORD),('part',w.WORD),('size',c.c_uint64),('state',w.DWORD),('prot',w.DWORD),('type',w.DWORD)]
k.OpenProcess.restype=w.HANDLE; k.VirtualQueryEx.argtypes=[w.HANDLE,c.c_uint64,c.POINTER(M),c.c_size_t]
h=k.OpenProcess(0x400,False,int(sys.argv[1])); a=0; m=M(); all={}
while a<0x7fffffff0000 and k.VirtualQueryEx(h,a,c.byref(m),c.sizeof(m)):
    if m.state==0x1000 and m.type!=0x1000000:
        e=all.setdefault(m.alloc,[0,m.type,m.prot]); e[0]+=m.size
    a=m.base+m.size
json.dump({str(b):e for b,e in all.items()},open(sys.argv[2],'w'))
