"""Generate an original stereo WAV in the gitignored local fixture directory."""
import math
from pathlib import Path
import struct
import wave

destination = Path(__file__).resolve().parent.parent / "fixtures/local/generated-stereo.wav"
destination.parent.mkdir(parents=True, exist_ok=True)
with wave.open(str(destination), "wb") as audio:
    audio.setnchannels(2)
    audio.setsampwidth(2)
    audio.setframerate(48_000)
    for frame in range(96_000):
        left = round(32767 * 0.1 * math.sin(2 * math.pi * 440 * frame / 48_000))
        right = round(32767 * 0.05 * math.sin(2 * math.pi * 660 * frame / 48_000))
        audio.writeframesraw(struct.pack("<hh", left, right))
print(destination)
