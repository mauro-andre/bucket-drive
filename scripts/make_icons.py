#!/usr/bin/env python3
"""Gera os ícones PNG do bucket-drive (tray 32px + app 32/128/256/512).
Sem dependências externas: desenha em buffer RGBA e escreve PNG via zlib."""
import struct, zlib, math, os

OUT = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "icons")
os.makedirs(OUT, exist_ok=True)

def write_png(path, w, h, px):
    raw = b"".join(b"\x00" + bytes(px[y * w * 4:(y + 1) * w * 4]) for y in range(h))
    def chunk(tag, data):
        c = tag + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c))
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9))
    png += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)

class Canvas:
    def __init__(self, size):
        self.s = size
        self.px = bytearray(size * size * 4)
    def set(self, x, y, rgba):
        if 0 <= x < self.s and 0 <= y < self.s:
            i = (y * self.s + x) * 4
            a = rgba[3] / 255
            for c in range(3):
                self.px[i + c] = int(rgba[c] * a + self.px[i + c] * (1 - a))
            self.px[i + 3] = max(self.px[i + 3], rgba[3])
    def rect(self, x0, y0, x1, y1, rgba):
        for y in range(int(y0), int(y1)):
            for x in range(int(x0), int(x1)):
                self.set(x, y, rgba)
    def ellipse(self, cx, cy, rx, ry, rgba):
        for y in range(int(cy - ry), int(cy + ry + 1)):
            for x in range(int(cx - rx), int(cx + rx + 1)):
                if ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1:
                    self.set(x, y, rgba)
    def trapezoid(self, y0, y1, xt0, xt1, xb0, xb1, rgba):
        for y in range(int(y0), int(y1)):
            t = (y - y0) / max(1, (y1 - y0 - 1))
            xa = xt0 + (xb0 - xt0) * t
            xb = xt1 + (xb1 - xt1) * t
            for x in range(int(xa), int(xb) + 1):
                self.set(x, y, rgba)
    def arc(self, cx, cy, r0, r1, rgba, upper=True):
        for y in range(self.s):
            for x in range(self.s):
                d = math.hypot(x - cx, y - cy)
                if r0 <= d <= r1 and ((y <= cy) if upper else (y >= cy)):
                    self.set(x, y, rgba)
    def rounded_bg(self, radius, rgba):
        s = self.s
        for y in range(s):
            for x in range(s):
                dx = min(x, s - 1 - x); dy = min(y, s - 1 - y)
                if dx < radius and dy < radius:
                    if math.hypot(radius - dx, radius - dy) > radius:
                        continue
                self.set(x, y, rgba)

def bucket(c, body, rim, scale=1.0, oy=0.0):
    """Balde estilo 'bucket' S3: alça, boca elíptica, corpo trapezoidal."""
    s = c.s / 32.0 * scale
    def S(v): return v * s
    cx = c.s / 2
    # alça
    c.arc(cx, S(11) + oy, S(8.2), S(9.8), body)
    # corpo
    c.trapezoid(S(11) + oy, S(28) + oy, S(6), S(26), S(9.5), S(22.5), body)
    # faixa inferior (sombra)
    c.trapezoid(S(24) + oy, S(28) + oy, S(8.9), S(23.1), S(9.5), S(22.5), tuple(max(0, v - 30) for v in body[:3]) + (255,))
    # boca
    c.ellipse(cx, S(11) + oy, S(10), S(3.2), rim)
    c.ellipse(cx, S(11) + oy, S(7.5), S(2.0), tuple(max(0, v - 60) for v in rim[:3]) + (255,))

IDLE = (122, 162, 247, 255)
RIM = (169, 193, 255, 255)
SYNC = (42, 195, 222, 255)
ERR = (247, 118, 142, 255)
PAUSE = (224, 175, 104, 255)
WHITE = (255, 255, 255, 255)

def tray_icon(name, color, overlay=None):
    c = Canvas(32)
    bucket(c, color, tuple(min(255, v + 40) for v in color[:3]) + (255,))
    if overlay == "sync":
        c.rect(11, 15, 13, 22, WHITE); c.trapezoid(13, 16, 12, 12, 9, 15, WHITE)   # seta cima
        c.rect(19, 17, 21, 24, WHITE); c.trapezoid(23, 26, 20, 20, 17, 23, WHITE) # seta baixo
    elif overlay == "error":
        c.rect(15, 14, 17, 21, WHITE); c.rect(15, 23, 17, 25, WHITE)
    elif overlay == "pause":
        c.rect(12, 15, 14, 24, WHITE); c.rect(18, 15, 20, 24, WHITE)
    write_png(os.path.join(OUT, name), 32, 32, c.px)

tray_icon("tray-idle.png", IDLE)
tray_icon("tray-sync.png", SYNC, "sync")
tray_icon("tray-error.png", ERR, "error")
tray_icon("tray-paused.png", PAUSE, "pause")

def app_icon(size, path):
    c = Canvas(size)
    c.rounded_bg(size * 0.19, (26, 27, 38, 255))
    k = size / 32.0
    # balde centralizado um pouco abaixo
    cc = Canvas(size)
    bucket(cc, IDLE, RIM, scale=0.82, oy=size * 0.06)
    # compõe cc sobre c
    for y in range(size):
        for x in range(size):
            i = (y * size + x) * 4
            a = cc.px[i + 3] / 255
            if a > 0:
                for ch in range(3):
                    c.px[i + ch] = int(cc.px[i + ch] * a + c.px[i + ch] * (1 - a))
                c.px[i + 3] = 255
    write_png(path, size, size, c.px)

app_icon(32, os.path.join(OUT, "32x32.png"))
app_icon(128, os.path.join(OUT, "128x128.png"))
app_icon(256, os.path.join(OUT, "128x128@2x.png"))
app_icon(512, os.path.join(OUT, "icon.png"))
print("ícones gerados em", os.path.normpath(OUT))