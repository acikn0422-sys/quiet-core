"""Build 500 private FLAC/MP3 fixtures from this project's original generated tones.

No downloads or copyrighted content. Usage: python3 scripts/make_library_fixtures.py
Output is fixtures/local/task011/music (Git ignored). The cover is original-cover.png.
"""
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parent.parent / 'fixtures/local'
OUT = ROOT / 'task011/music'

def syncsafe(value):
    return bytes(((value >> 21) & 127, (value >> 14) & 127, (value >> 7) & 127, value & 127))

def tags(index):
    return {'TITLE': f'Synth track {index:03}', 'ARTIST': f'Artist {index // 50}',
            'ALBUM': f'Album {index // 50}', 'ALBUMARTIST': f'Artist {index // 50}',
            'TRACKNUMBER': str(index % 50 + 1), 'DATE': '2026', 'GENRE': 'Original test tones'}

def flac(source, values, cover):
    assert source[:4] == b'fLaC'
    blocks, offset = [], 4
    while True:
        kind, size = source[offset] & 127, int.from_bytes(source[offset + 1:offset + 4], 'big')
        last = bool(source[offset] & 128)
        if kind not in (4, 6): blocks.append((kind, source[offset + 4:offset + 4 + size]))
        offset += 4 + size
        if last: break
    vendor = b'Quiet Core original fixture'
    comments = struct.pack('<I', len(vendor)) + vendor + struct.pack('<I', len(values))
    for key, value in values.items():
        value = f'{key}={value}'.encode()
        comments += struct.pack('<I', len(value)) + value
    width, height = struct.unpack('>II', cover[16:24])
    mime = b'image/png'
    picture = struct.pack('>II', 3, len(mime)) + mime + struct.pack('>I', 0)
    picture += struct.pack('>IIIII', width, height, 32, 0, len(cover)) + cover
    blocks.extend([(4, comments), (6, picture)])
    result = b'fLaC'
    for i, (kind, data) in enumerate(blocks):
        result += bytes([kind | (128 if i == len(blocks) - 1 else 0)]) + len(data).to_bytes(3, 'big') + data
    return result + source[offset:]

def mp3(source, values, cover):
    if source[:3] == b'ID3':
        size = sum((source[6+i] & 127) << (21-7*i) for i in range(4))
        source = source[10+size:]
    body = b''
    mapping = {'TITLE':'TIT2','ARTIST':'TPE1','ALBUM':'TALB','ALBUMARTIST':'TPE2','TRACKNUMBER':'TRCK','DATE':'TDRC','GENRE':'TCON'}
    for key, value in values.items():
        data = b'\x03' + value.encode()
        body += mapping[key].encode() + syncsafe(len(data)) + b'\x00\x00' + data
    data = b'\x03image/png\x00\x03\x00' + cover
    body += b'APIC' + syncsafe(len(data)) + b'\x00\x00' + data
    return b'ID3\x04\x00\x00' + syncsafe(len(body)) + body + source

if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, default=OUT)
    OUT = parser.parse_args().output
    assert not OUT.exists(), 'Preserve existing fixtures; choose a new private output before rerunning.'
    sources = {ext: (ROOT / f'generated-stereo.{ext}').read_bytes() for ext in ['flac', 'mp3']}
    cover = (ROOT / 'original-cover.png').read_bytes()
    for i in range(500):
        ext = 'flac' if i % 2 == 0 else 'mp3'
        folder = OUT / f'Album {i // 50}'
        folder.mkdir(parents=True, exist_ok=True)
        payload = flac(sources[ext], tags(i), cover) if ext == 'flac' else mp3(sources[ext], tags(i), cover)
        (folder / f'{i:03} 中文 test.{ext}').write_bytes(payload)
    (OUT / '.quiet-core-original-fixtures').write_text('Quiet Core Task 011 original generated test tones\n')
    print(f'Created 250 FLAC + 250 MP3 original tagged fixtures with one deduplicated cover: {OUT}')
