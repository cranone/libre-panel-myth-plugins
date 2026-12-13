"""Measure dual-panel throughput. Real hardware by explicit flag."""
import argparse, sys, time, ctypes
from pathlib import Path
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/"plugins/myth-libusb0"))
from myth_libusb0 import native as usb
p=argparse.ArgumentParser()
p.add_argument('--hardware',action='store_true')
p.add_argument('--seconds',type=int,default=45)
args=p.parse_args()
from unittest.mock import patch
dll=ctypes.CDLL(str(root/'native/target'/('release' if args.hardware else 'debug')/'myth_usb.dll'))
if not args.hardware and dll.myth_simulation()!=1: raise RuntimeError('Not simulator')
with patch.object(usb.c,'CDLL',return_value=dll): usb.library()
images=[[bytes([20,65+j,96])*(w*h) for j in range(30)] for w,h in [(320,240),(960,360)]]
keys={}
def stats():
    return [[usb.call(6,keys[i],k) for k in range(6)] for i in [1,0]]
try:
    for i in [1,0]:
        keys[i]=usb.call(usb.OPEN,arg=i)
    for seconds in [5,args.seconds]:
        before=stats()
        start=time.perf_counter()
        j=0
        while (elapsed:=time.perf_counter()-start)<seconds:
            for i in [1,0]:
                usb.call(usb.FRAME,keys[i],data=images[i][j%30])
            j+=1
            time.sleep(max(0,start+j/60-time.perf_counter()))
        after=stats()
        ok=True
        for target,a,b in zip([30,15],before,after):
            inputs,frames,repeats,errors,encode,wire=[y-x for x,y in zip(a,b)]
            print(seconds,target,inputs,frames,repeats,errors,round(frames/elapsed,3),encode//max(1,frames),wire//max(1,frames),flush=True)
            ok &= frames/elapsed>=target*.95 and errors==0
    if not ok: raise SystemExit('cadence failed')
finally:
    for key in keys.values(): usb.call(usb.CLOSE,key)
