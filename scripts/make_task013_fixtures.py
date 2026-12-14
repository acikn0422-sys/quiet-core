"""Generate original 2-second stereo FLACs, refusing to overwrite any fixture."""
from pathlib import Path
import argparse, hashlib, math, struct
root=Path(__file__).resolve().parent.parent/'fixtures/local/task013-a'
root.mkdir(parents=True,exist_ok=True)
def crc(data,bits,poly):
    value=0
    for b in data:
        value^=b<<(bits-8)
        for _ in range(8): value=((value<<1)^poly) if value&(1<<(bits-1)) else value<<1
        value&=(1<<bits)-1
    return value
parser=argparse.ArgumentParser()
parser.add_argument("--rates",type=int,nargs="+",default=[32000,44100,48000])
for rate in parser.parse_args().rates:
    frames=rate*2;block=4096
    samples=[(round(12000*math.sin(math.tau*440*i/rate)),round(6000*math.sin(math.tau*660*i/rate))) for i in range(frames)]
    pcm=b''.join(struct.pack('<hh',*s) for s in samples)
    info=struct.pack('>HH',block,block)+bytes(6)+((rate<<44)|(1<<41)|(15<<36)|frames).to_bytes(8,'big')+hashlib.md5(pcm).digest()
    path=root/f'sine-{rate}.flac'
    with path.open('xb') as f:
        f.write(b'fLaC'+b'\x80\x00\x00\x22'+info)
        for index,start in enumerate(range(0,frames,block)):
            count=min(block,frames-start)
            head=bytearray(b'\xff\xf8\x70\x18'+chr(index).encode()+struct.pack('>H',count-1));head.append(crc(head,8,7))
            data=head
            for c in range(2): data+=b'\x02'+b''.join(struct.pack('>h',s[c]) for s in samples[start:start+count])
            f.write(data+struct.pack('>H',crc(data,16,0x8005)))
    print(path)
