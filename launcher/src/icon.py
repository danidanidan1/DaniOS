# Draws launcher.ico: a blue rounded square with a white "D". Plain Python, no libraries.
# After a change: python icon.py && windres app.rc app.o
import struct, os, zlib
def pixel(x, y):  # x, y in 0..1
    def round_box(x0, y0, x1, y1, r):
        dx = max(x0 + r - x, 0, x - (x1 - r)); dy = max(y0 + r - y, 0, y - (y1 - r))
        return x0 <= x <= x1 and y0 <= y <= y1 and dx * dx + dy * dy <= r * r
    if not round_box(0.02, 0.02, 0.98, 0.98, 0.24):
        return None
    inside = 0.30 <= y <= 0.70 and 0.32 <= x <= 0.50 or (x - 0.50) ** 2 + (y - 0.50) ** 2 <= 0.20 ** 2 and x >= 0.50
    hole = 0.39 <= y <= 0.61 and 0.41 <= x <= 0.50 or (x - 0.50) ** 2 + (y - 0.50) ** 2 <= 0.11 ** 2 and x >= 0.50
    if inside and not hole:
        return (255, 255, 255)
    k = y
    return (int(0x74 - 0x20 * k), int(0x90 - 0x26 * k), int(0xF8 - 0x22 * k))
def image(n, s=4):
    rows = []
    for j in range(n - 1, -1, -1):
        row = b''
        for i in range(n):
            got = [pixel((i + (a + .5) / s) / n, (j + (b + .5) / s) / n) for a in range(s) for b in range(s)]
            on = [g for g in got if g]
            if on:
                r, g, b = [sum(c[k] for c in on) // len(on) for k in range(3)]
                row += bytes((b, g, r, 255 * len(on) // (s * s)))
            else:
                row += bytes(4)
        rows.append(row)
    mask = bytes((n + 31) // 32 * 4) * n
    return struct.pack('<IiiHHIIiiII', 40, n, n * 2, 1, 32, 0, 0, 0, 0, 0, 0) + b''.join(rows) + mask
def png(n):  # the big size as PNG, or the file would grow by 260 KB; docks and large icons use it
    d = image(n, 3)[40:]
    rows = [d[i * n * 4:(i + 1) * n * 4] for i in range(n - 1, -1, -1)]
    raw = b''.join(b'\0' + b''.join(bytes((r[i + 2], r[i + 1], r[i], r[i + 3])) for i in range(0, n * 4, 4)) for r in rows)
    part = lambda k, v: struct.pack('>I', len(v)) + k + v + struct.pack('>I', zlib.crc32(k + v))
    return b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', n, n, 8, 6, 0, 0, 0)) + part(b'IDAT', zlib.compress(raw, 9)) + part(b'IEND', b'')
sizes = [16, 20, 24, 32, 48, 64, 256]
data = [png(n) if n == 256 else image(n) for n in sizes]
out = struct.pack('<HHH', 0, 1, len(sizes)); at = 6 + 16 * len(sizes)
for n, d in zip(sizes, data):
    out += struct.pack('<BBBBHHII', n % 256, n % 256, 0, 0, 1, 32, len(d), at); at += len(d)
open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'launcher.ico'), 'wb').write(out + b''.join(data))
