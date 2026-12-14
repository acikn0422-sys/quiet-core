"""011-D acceptance using original synthesized audio; no user music is modified.
Build task011_d_probe first, then run this script. macOS afconvert supplies AAC.
"""
from pathlib import Path
import json, os, shutil, sqlite3, struct, subprocess, tempfile
from make_library_fixtures import flac, syncsafe
ROOT=Path(__file__).resolve().parent.parent
WORK=Path(tempfile.mkdtemp(prefix="quiet-core-011d-"))
MUSIC=WORK/'music'; MUSIC.mkdir(); DATA=WORK/'data'
SOURCE=ROOT/'fixtures/local'; PROBE=ROOT/'src-tauri/target/debug/examples/task011_d_probe'
TITLE='初音ミクのテスト曲'; ARTIST='テスト歌手'
def atom(kind,payload): return struct.pack('>I',len(payload)+8)+kind+payload
def mp3(title):
    source=(SOURCE/'generated-stereo.mp3').read_bytes()
    if source[:3]==b'ID3':
        size=sum((source[6+i]&127)<<(21-7*i) for i in range(4));source=source[10+size:]
    values={'TIT2':title,'TPE1':ARTIST,'TALB':'日本語アルバム','TPE2':'Album artist','TRCK':'03/12','TPOS':'01/02','TDRC':'2011-03-09','TCON':'Original tones'}
    body=b''
    for key,value in values.items():
        payload=b'\x03'+value.encode();body+=key.encode()+syncsafe(len(payload))+b'\0\0'+payload
    return b'ID3\x04\0\0'+syncsafe(len(body))+body+source
values={'TITLE':TITLE,'ARTIST':ARTIST,'ALBUM':'日本語アルバム','ALBUMARTIST':'Album artist','TRACKNUMBER':'03/12','DISCNUMBER':'01/02','DATE':'2011-03-09','GENRE':'Original tones'}
(MUSIC/'日本語.flac').write_bytes(flac((SOURCE/'generated-stereo.flac').read_bytes(),values,(SOURCE/'original-cover.png').read_bytes()))
(MUSIC/'日本語.mp3').write_bytes(mp3(TITLE))
shutil.copy2(SOURCE/'generated-stereo.wav',MUSIC/'no-tags.wav')
# Another native source bit depth, still generated silence.
import wave
with wave.open(str(MUSIC/'24-bit.wav'),'wb') as w:
    w.setparams((2,3,48000,0,'NONE','not compressed'));w.writeframes(b'\0'*(4800*6))
# Encode our original tone as M4A, then replace only metadata using existing free space.
m4a=WORK/'base.m4a';subprocess.run(['/usr/bin/afconvert','-f','m4af','-d','aac',str(SOURCE/'generated-stereo.wav'),str(m4a)],check=True)
b=m4a.read_bytes()
def atoms(data):
    pos=0
    while pos<len(data):
        n=int.from_bytes(data[pos:pos+4],'big');assert n>=8
        yield data[pos+4:pos+8],data[pos+8:pos+n];pos+=n
parts=list(atoms(b)); moov=next(payload for key,payload in parts if key==b'moov')
items=[]
for key,value in [(b'\xa9nam',TITLE),(b'\xa9ART',ARTIST),(b'\xa9alb','日本語アルバム'),(b'aART','Album artist'),(b'\xa9day','2011-03-09'),(b'\xa9gen','Original tones')]:
    items.append(atom(key,atom(b'data',struct.pack('>II',1,0)+value.encode())))
for key,n,total in [(b'trkn',3,12),(b'disk',1,2)]: items.append(atom(key,atom(b'data',struct.pack('>IIHHHH',0,0,0,n,total,0))))
meta=atom(b'meta',b'\0'*4+atom(b'hdlr',b'\0'*8+b'mdir'+b'appl'+b'\0'*9)+atom(b'ilst',b''.join(items)))
newmoov=atom(b'moov',b''.join(atom(k,v) for k,v in atoms(moov) if k!=b'udta')+atom(b'udta',meta))
out=b''; delta=len(newmoov)-(len(moov)+8)
for key,payload in parts:
    if key==b'moov': out+=newmoov
    elif key==b'free': assert len(payload)>=delta;out+=atom(key,b'\0'*(len(payload)-delta))
    else: out+=atom(key,payload)
assert out.index(b'mdat')==b.index(b'mdat')
(MUSIC/'日本語.m4a').write_bytes(out)
(MUSIC/'.quiet-core-original-fixtures').write_text('Quiet Core Task 011 original generated test tones\n')
def run(mode='scan'):
    payload=json.loads(subprocess.check_output([str(PROBE),mode,str(MUSIC),str(DATA)]))
    (WORK/f'result-{len(list(WORK.glob("result-*.json"))):02}.json').write_text(json.dumps(payload,ensure_ascii=False,indent=2))
    if mode!='snapshot': assert payload['overview']['scan']['state']=='completed',payload
    return payload
first=run(); rows={t['fileName']:t for t in first['tracks']}; assert first['overview']['scan']['probed']==5
ids={k:v['id'] for k,v in rows.items()}
for name in ['日本語.flac','日本語.mp3','日本語.m4a']:
    t=rows[name]
    assert (t['title'],t['artist'],t['trackNumber'],t['trackTotal'],t['discNumber'],t['discTotal'],t['year'])==(TITLE,ARTIST,3,12,1,2,2011),t
    assert t['sampleRate']==48000 and t['channels']==2 and 1900<t['durationMs']<2200,t
    assert t['metadataStatus']=='ready' and t['metadataVersion']>0 and t['metadataIndexedAt'] is not None,t
assert rows['no-tags.wav']['title'] is None and rows['no-tags.wav']['artist'] is None
assert rows['24-bit.wav']['bitsPerSample']==24
assert rows['日本語.flac']['bitsPerSample']==16
assert rows['日本語.mp3']['bitsPerSample'] is None and rows['日本語.m4a']['bitsPerSample'] is None
assert run()['overview']['scan']['probed']==0
print('PASS: FLAC / MP3 / M4A / 16-bit and 24-bit WAV; Unicode tags, 03/12, dates, NULLs, technical metadata; unchanged zero probes')
with sqlite3.connect(DATA/'library.db') as c: c.execute("UPDATE tracks SET metadata_version=0,metadata_status='pending'")
assert run()['overview']['scan']['probed']==5
assert run()['overview']['scan']['probed']==0
(MUSIC/'日本語.mp3').write_bytes(mp3('更新した日本語の曲'))
changed=run();new=next(t for t in changed['tracks'] if t['fileName']=='日本語.mp3')
assert new['id']==ids['日本語.mp3'] and new['title']=='更新した日本語の曲'
# Keep the exact fingerprint while moving a file away and back.
missing=MUSIC/'日本語.flac'; held=WORK/'held.flac';missing.rename(held)
assert run()['overview']['scan']['missing']==1
held.rename(missing); restored=run();assert restored['overview']['scan']['probed']==0
assert {t['fileName']:t['id'] for t in restored['tracks']}==ids
old=next(t for t in restored['tracks'] if t['fileName']=='日本語.flac'); saved=missing.read_bytes(); missing.write_bytes(b'broken header')
failed=run();bad=next(t for t in failed['tracks'] if t['fileName']=='日本語.flac')
assert failed['overview']['scan']['failed']==1 and not bad['missing'] and bad['metadataStatus']=='error'
for key in ['id','title','artist','metadataVersion','metadataIndexedAt']: assert bad[key]==old[key],(key,bad,old)
assert bad['metadataError']
missing.write_bytes(saved); assert run()['overview']['scan']['failed']==0
assert run('reindex')['overview']['scan']['probed']==5
snapshot=run('snapshot');assert snapshot['overview']['scan']['state']=='idle'
assert {t['fileName']:t['id'] for t in snapshot['tracks']}==ids
with sqlite3.connect(DATA/'library.db') as c: assert c.execute('PRAGMA quick_check').fetchone()[0]=='ok'
print('PASS: v0 unchanged backfill, tag update ID, missing/recovery ID, error value retention, force reindex, separate-process persistence')
print('Evidence:',WORK)
