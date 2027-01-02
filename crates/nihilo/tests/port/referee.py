"""The sum of a program as Python finds it: over address and bytes of all that is loaded, with the word itself as 0. And a frame that Python has made."""

import binascii
import struct
import sys
import zlib

elf = open(sys.argv[1], "rb").read()
phoff, shoff = struct.unpack_from("<II", elf, 28)
phentsize, phnum, shentsize, shnum = struct.unpack_from("<4H", elf, 42)
sections = [struct.unpack_from("<10I", elf, shoff + i * shentsize) for i in range(shnum)]


def symbol(name):
    for s in sections:
        if s[1] != 2:  # SHT_SYMTAB
            continue
        names = sections[s[6]][4]
        for at in range(s[4], s[4] + s[5], 16):
            text, value, size = struct.unpack_from("<III", elf, at)
            if elf[names + text : elf.index(b"\0", names + text)] == name:
                return value
    sys.exit("no such word")


word = symbol(b"nh_program")
total = b""
for i in range(phnum):
    kind, offset, address, stored, size = struct.unpack_from("<5I", elf, phoff + i * phentsize)
    if kind != 1 or size == 0:  # PT_LOAD
        continue
    data = bytearray(elf[offset : offset + size])
    if address <= word < address + size:
        said = struct.unpack_from("<I", data, word - address)[0]
        data[word - address : word - address + 4] = bytes(4)
    total += struct.pack("<I", stored) + data
assert said == zlib.crc32(total), (said, zlib.crc32(total))


def framed(content):
    whole = content + struct.pack("<H", binascii.crc_hqx(content, 0xFFFF))
    return b"".join(bytes([len(p) + 1]) + p for p in whole.split(b"\0")) + b"\0"


hello = b"H" + bytes([2, 0, 1, 0]) + struct.pack("<I", said)
row = b"R\0" + struct.pack("<Ii", 2_500_000, -1500)
print(said, (framed(hello) + framed(b"N\0" + struct.pack("<i", 1000) + b"turn\0rad") + framed(row)).hex())
