"""Original 60s, 48k stereo WAV + verbatim lossless FLAC for seek validation.
The fixed-block stream declares equal min/max lengths; the final block may be shorter.
No third-party encoder or recording is needed. Generated media remains Git-ignored.
"""
from pathlib import Path
import hashlib, struct, wave
p=Path(__file__).resolve().parent.parent
root=p/'fixtures/local'
root.mkdir(parents=True,exist_ok=True)
source=root/'task006-pause-48k.wav'
if not source.exists(): source=root/'generated-stereo.wav'
if not source.exists(): raise SystemExit('First run scripts/make_decode_fixture.py to create the original WAV source.')
with wave.open(str(source),'rb') as w:
 rate=w.getframerate();channels=w.getnchannels();original=w.readframes(w.getnframes())
 pcm=(original*(rate*60//w.getnframes()+1))[:rate*60*4]
 assert rate==48000 and channels==2 and w.getsampwidth()==2
with wave.open(str(root/'task007-clock-48k.wav'),'wb') as w:
 w.setnchannels(2);w.setsampwidth(2);w.setframerate(rate);w.writeframes(pcm)
total=len(pcm)//4; block=4096
info=struct.pack('>HH',block,block)+bytes(6)
info+=((rate<<44)|(1<<41)|(15<<36)|total).to_bytes(8,'big')+hashlib.md5(pcm).digest()
table8=[];table16=[]
for i in range(256):
 c=i
 for _ in range(8):c=((c<<1)^0x07) if c&0x80 else c<<1
 table8.append(c&255)
 c=i<<8
 for _ in range(8):c=((c<<1)^0x8005) if c&0x8000 else c<<1
 table16.append(c&65535)
def crc8(data):
 c=0
 for b in data:c=table8[c^b]
 return c
def crc16(data):
 c=0
 for b in data:c=((c<<8)&65535)^table16[(c>>8)^b]
 return c
with open(root/'task007-clock-48k.flac','wb') as f:
 f.write(b'fLaC'+b'\x80\x00\x00\x22'+info)
 for idx,start in enumerate(range(0,total,block)):
  count=min(block,total-start)
  head=bytearray(b'\xff\xf8\x70\x18'+chr(idx).encode('utf-8')+struct.pack('>H',count-1))
  head.append(crc8(head))
  values=struct.unpack('<'+'h'*(count*2),pcm[start*4:(start+count)*4])
  data=head+b'\x02'+struct.pack('>'+'h'*count,*values[::2])+b'\x02'+struct.pack('>'+'h'*count,*values[1::2])
  f.write(data+struct.pack('>H',crc16(data)))
print(root/'task007-clock-48k.wav')
print(root/'task007-clock-48k.flac')
