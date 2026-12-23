"""Packs the files of a directory: archive.py mode directory out.zip"""

import io
import struct
import sys
import zipfile
import zlib
from pathlib import Path


class Pipe(io.RawIOBase):
    """A file that cannot go back, so that sizes follow the data."""

    def __init__(self, out):
        self.out = out

    def writable(self):
        return True

    def seekable(self):
        return False

    def write(self, data):
        return self.out.write(data)


def pack(out, files, method, level, folder=""):
    with zipfile.ZipFile(out, "w", method, compresslevel=level) as z:
        z.comment = b"ordered by hand"
        if folder:
            z.writestr(folder, b"")
        for p in files:
            z.write(p, folder + p.name)


def bomb(out, count, content, times):
    """Archive of `count` files, each of them `times` times the same megabyte."""
    packer = zlib.compressobj(9, zlib.DEFLATED, -15)
    data, crc = b"", 0
    for _ in range(times):
        data += packer.compress(content)
        crc = zlib.crc32(content, crc)
    data += packer.flush()
    folder, at = b"", 0
    for i in range(count):
        name = b"copper%d.GTL" % i
        head = struct.pack("<HHHHHLLLHH", 20, 0, 8, 0, 0x21, crc, len(data), times * len(content), len(name), 0)
        folder += b"PK\x01\x02" + struct.pack("<H", 20) + head + struct.pack("<HHHLL", 0, 0, 0, 0, at) + name
        at += out.write(b"PK\x03\x04" + head + name + data)
    out.write(folder + b"PK\x05\x06" + struct.pack("<HHHHLLH", 0, 0, count, count, len(folder), at, 0))


mode, directory, target = sys.argv[1:4]
files = sorted(Path(directory).iterdir())
with open(target, "wb") as out:
    if mode == "stored":
        pack(out, files, zipfile.ZIP_STORED, None)
    elif mode == "fast":
        pack(out, files, zipfile.ZIP_DEFLATED, 1, "gerber/")
    elif mode == "small":
        pack(out, files, zipfile.ZIP_DEFLATED, 9)
    elif mode == "piped":
        pack(Pipe(out), files, zipfile.ZIP_DEFLATED, 6)
    elif mode == "nested":
        inner = io.BytesIO()
        pack(inner, files, zipfile.ZIP_DEFLATED, 6)
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr("board.zip", inner.getvalue())
            z.writestr("__MACOSX/._board.zip", b"nothing")
    elif mode == "large":
        bomb(out, 20, bytes(1 << 20), 300)
    elif mode == "many":
        bomb(out, 900, b"D10*" * (1 << 18), 60)
    else:
        sys.exit("what is " + mode)
