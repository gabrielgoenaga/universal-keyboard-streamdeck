"""Genera los recursos gráficos y el sonido predeterminado (sin dependencias externas)."""
from __future__ import annotations

import math
import struct
import sys
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from PIL import Image, ImageDraw, ImageFilter  # noqa: E402


def _lerp(a, b, t):
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))


def make_icon() -> None:
    assets = ROOT / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    scale = 4
    size = 256 * scale
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    # Fondo degradado redondeado
    grad = Image.new("RGBA", (size, size))
    px = grad.load()
    c1, c2 = (124, 92, 255), (34, 211, 238)
    for y in range(size):
        for x in range(size):
            t = min(1.0, (x / size) * 0.55 + (y / size) * 0.45)
            px[x, y] = (*_lerp(c1, c2, t), 255)
    mask = Image.new("L", (size, size), 0)
    md = ImageDraw.Draw(mask)
    md.rounded_rectangle([8 * scale, 8 * scale, 248 * scale, 248 * scale], radius=56 * scale, fill=255)
    img.paste(grad, (0, 0), mask)

    # Sombra interior suave
    shadow = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    for i, (x0, y0, x1, y1, r) in enumerate(
        [
            (52, 50, 120, 118, 20),
            (136, 50, 204, 118, 20),
            (52, 134, 120, 202, 20),
            (136, 134, 204, 202, 20),
        ]
    ):
        col = (15, 23, 42, 115) if i != 3 else (255, 255, 255, 240)
        sd.rounded_rectangle(
            [x0 * scale, y0 * scale, x1 * scale, y1 * scale], radius=r * scale, fill=col
        )
    # Sombra desplazada
    blur = shadow.filter(ImageFilter.GaussianBlur(3 * scale))
    img.alpha_composite(Image.composite(blur, Image.new("RGBA", (size, size), (0, 0, 0, 0)), mask))
    draw = ImageDraw.Draw(img)
    tiles = [
        (52, 46, 120, 114, 20, (255, 255, 255, 58)),
        (136, 46, 204, 114, 20, (255, 255, 255, 58)),
        (52, 130, 120, 198, 20, (255, 255, 255, 58)),
        (136, 130, 204, 198, 20, (255, 255, 255, 245)),
    ]
    for x0, y0, x1, y1, r, col in tiles:
        draw.rounded_rectangle(
            [x0 * scale, y0 * scale, x1 * scale, y1 * scale], radius=r * scale, fill=col
        )
    # Símbolo de reproducción en la tecla destacada
    tri = [(160 * scale, 148 * scale), (160 * scale, 180 * scale), (188 * scale, 164 * scale)]
    draw.polygon(tri, fill=(91, 60, 224, 255))
    # Puntito de estado
    draw.ellipse([84 * scale, 70 * scale, 100 * scale, 86 * scale], fill=(255, 255, 255, 235))
    draw.ellipse([164 * scale, 70 * scale, 176 * scale, 82 * scale], fill=(255, 255, 255, 190))
    draw.ellipse([80 * scale, 156 * scale, 96 * scale, 172 * scale], fill=(255, 255, 255, 190))

    small = img.resize((256, 256), Image.LANCZOS)
    small.save(assets / "icon.png")
    small.save(assets / "icon.ico", format="ICO", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    # Copia para la bandeja (tamaño cómodo)
    img.resize((64, 64), Image.LANCZOS).save(assets / "tray.png")
    print("Iconos generados en", assets)


def make_sound() -> None:
    folder = ROOT / "assets" / "sounds"
    folder.mkdir(parents=True, exist_ok=True)
    sr = 44100
    duration = 0.85
    n = int(sr * duration)
    notes = [
        (0.00, 0.30, 659.25),   # E5
        (0.09, 0.30, 830.61),   # G#5
        (0.18, 0.55, 987.77),   # B5
        (0.27, 0.55, 1318.51),  # E6
    ]
    samples = [0.0] * n
    for start, dur, freq in notes:
        i0 = int(start * sr)
        length = int(dur * sr)
        for k in range(length):
            idx = i0 + k
            if idx >= n:
                break
            t = k / sr
            attack = min(1.0, t / 0.008)
            decay = math.exp(-t * (4.2 if dur < 0.4 else 3.2))
            env = attack * decay
            tone = (
                math.sin(2 * math.pi * freq * t)
                + 0.35 * math.sin(2 * math.pi * freq * 2 * t)
                + 0.14 * math.sin(2 * math.pi * freq * 3 * t)
            )
            samples[idx] += 0.22 * env * tone
    peak = max(1e-9, max(abs(s) for s in samples))
    norm = 0.82 / peak
    with wave.open(str(folder / "notificacion.wav"), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(sr)
        frames = bytearray()
        for s in samples:
            v = int(max(-1.0, min(1.0, s * norm)) * 32767)
            frames += struct.pack("<hh", v, v)
        wf.writeframes(bytes(frames))
    print("Sonido generado en", folder / "notificacion.wav")


if __name__ == "__main__":
    make_icon()
    make_sound()
