"""Original Task 005 playback fixtures; outputs remain private and Git-ignored."""
import math
from pathlib import Path
import struct
import wave

root = Path(__file__).resolve().parent.parent / "fixtures/local"
root.mkdir(parents=True, exist_ok=True)


def write(name, rate, channels, seconds, sample):
    path = root / name
    with wave.open(str(path), "wb") as audio:
        audio.setnchannels(channels)
        audio.setsampwidth(2)
        audio.setframerate(rate)
        for second in range(seconds):
            block = bytearray()
            for frame in range(rate):
                values = sample(second + frame / rate)
                block.extend(struct.pack("<" + "h" * channels, *(round(32767 * value) for value in values)))
            audio.writeframesraw(block)
    print(path)


for filename, rate, channels in [("generated-96k.wav", 96000, 2), ("unsupported-3ch.wav", 48000, 3)]:
    write(filename, rate, channels, 2, lambda t: [0.05 * math.sin(math.tau * 440 * t)] * channels)

notes = [261.6256, 329.6276, 391.9954, 523.2511, 220, 261.6256, 329.6276, 440]


def music(t):
    beat = int(t * 4)
    phase = t * 4 - beat
    envelope = min(1, phase / 0.04) * max(0, 1 - phase) ** 2
    hz = notes[beat % len(notes)]
    left = 0.07 * envelope * (math.sin(math.tau * hz * t) + 0.15 * math.sin(math.tau * 2 * hz * t))
    right = 0.06 * envelope * math.sin(math.tau * hz * t) + 0.012 * math.sin(math.tau * 130.8128 * t) * math.sin(math.pi * (t % 2) / 2) ** 2
    return left, right


write("generated-music-44k.wav", 44100, 2, 30, music)
