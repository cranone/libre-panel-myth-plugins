"""Check first frames after each independent pair of opens. Real hardware by explicit flag."""
import argparse, sys, time, ctypes
from pathlib import Path
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/"plugins/myth-libusb0"))
from myth_libusb0 import native as usb
p=argparse.ArgumentParser()
p.add_argument('--hardware',action='store_true')
p.add_argument('--runs',type=int,default=2)
args=p.parse_args()
from unittest.mock import patch
dll=ctypes.CDLL(str(root/'native/target'/('release' if args.hardware else 'debug')/'myth_usb.dll'))
if not args.hardware and dll.myth_simulation()!=1: raise RuntimeError('Not simulator')
with patch.object(usb.c,'CDLL',return_value=dll): usb.library()
images=[[bytes(color)*(w*h) for color in [(18,68,84),(26,96,110),(37,112,129)]] for w,h in [(320,240),(960,360)]]
for n in range(args.runs):
    keys={}
    try:
        for i in [1,0]:
            keys[i]=usb.call(usb.OPEN,arg=i)
            usb.call(usb.FRAME,keys[i],data=images[i][0])
            deadline=time.monotonic()+4
            while not usb.call(usb.STATUS,keys[i]):
                if time.monotonic()>deadline: raise TimeoutError("initial frame")
                time.sleep(.03)
        for j in [1,2]:
            time.sleep(.28)
            for i in [1,0]:
                usb.call(usb.FRAME,keys[i],data=images[i][j])
        time.sleep(.4)
        counts=[usb.call(usb.STATUS,keys[i])//(len(images[i][0])*2//3+16) for i in [1,0]]
        print(n+1,counts,flush=True)
        if min(counts)<3: raise RuntimeError('incomplete')
    finally:
        for key in keys.values():usb.call(usb.CLOSE,key)
    time.sleep(.5)
