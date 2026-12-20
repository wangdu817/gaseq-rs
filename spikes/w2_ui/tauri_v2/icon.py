import struct
import zlib
from pathlib import Path

def chunk(name, body):
    return struct.pack(">I", len(body)) + name + body + struct.pack(">I", zlib.crc32(name + body))

size = 32
pixels = b"".join(b"\0" + bytes([38, 82, 131, 255]) * size for _ in range(size))
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", size,size,8,6,0,0,0))
png += chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b"")
folder = Path(__file__).parent / "icons"
folder.mkdir(exist_ok=True)
(folder / "icon.png").write_bytes(png)
(folder / "icon.ico").write_bytes(
    struct.pack("<3H4B2H2I", 0,1,1,size,size,0,0,1,32,len(png),22) + png
)
