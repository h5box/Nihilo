"""Who gets in, and what the wire does with frames that are no good."""

import json
import os
import socket
import stat
import sys
import urllib.parse

from guest import Guest
from websockets.exceptions import ConnectionClosed, InvalidStatus
from websockets.sync.client import connect

at = sys.argv[1]
u = urllib.parse.urlsplit(at)
assert u.hostname == "127.0.0.1" and len(u.path.split("/")[1]) == 32, at
assert stat.S_IMODE(os.stat("build/dev/wire").st_mode) == 0o600


def says(text):
    with socket.create_connection((u.hostname, u.port), 10) as s:
        s.sendall(text.encode())
        said = b""
        try:
            while more := s.recv(4096):
                said += more
        except ConnectionResetError:
            # It has not read all that it did not want.
            pass
        return said.split(b"\r\n")[0].decode()


def get(path, host=u.netloc, **more):
    lines = "".join(f"{k}: {v}\r\n" for k, v in more.items())
    return says(f"GET {path} HTTP/1.1\r\nHost: {host}\r\n{lines}\r\n")


page = u.path.removesuffix("wire")
assert get(page) == "HTTP/1.1 200 OK"
assert get(page, f"localhost:{u.port}") == "HTTP/1.1 200 OK"
assert get("/") == get("/wire") == get("/" + "0" * 32 + "/") == get(page + "x") == "HTTP/1.1 404 Not Found"
# A page whose own name points at this computer (DNS rebinding), and a page of another site
assert get(page, f"example.org:{u.port}") == "HTTP/1.1 403 Forbidden"
assert get(page, Origin="http://example.org") == "HTTP/1.1 403 Forbidden"
assert get(page + "module") == "HTTP/1.1 404 Not Found"
assert get(u.path) == "HTTP/1.1 426 Upgrade Required"
assert says("POST / HTTP/1.1\r\n\r\n") == says("\x16\x03\x01 hello\r\n") == "HTTP/1.1 400 Bad Request"
assert says("GET / HTTP/1.1\r\n" + "x: y\r\n" * 5000) in ("HTTP/1.1 400 Bad Request", "")
# Half a request, and then nothing
with socket.create_connection((u.hostname, u.port), 10) as s:
    s.sendall(b"GET / HT")
    assert s.recv(100).startswith(b"HTTP/1.1 400")


def refused(address, **more):
    try:
        with connect(address, **more):
            pass
    except InvalidStatus as e:
        return e.response.status_code
    raise AssertionError("came in")


assert refused(at.replace(page, "/" + "0" * 32 + "/")) == 404
assert refused(at, origin="http://example.org") == 403
for origin in ["null", f"http://{u.netloc}"]:
    with connect(at, origin=origin) as wire:
        assert json.loads(wire.recv(10))["clock"] == "wall"

guest = Guest(at)
# In pieces, with a ping between them
guest.wire.send(iter(['{"do":"st', 'ep","seconds"', ':0,"id":"a"}']))
assert guest.wire.ping(b"are you there?").wait(10)
while (said := guest.take(10)) is None:
    pass
assert said["id"] == "a" and "seconds" in said, said
for no_request in ["", "{", "[]", "7", '{"do":7}', '{"do":"step"}', '{"do":"step","seconds":1e999}', "\0"]:
    guest.wire.send(no_request)
    said = json.loads(guest.wire.recv(10))
    assert said["error"][0]["code"] in ("T013", "T016"), said


def closed(message):
    other = Guest(at)
    try:
        other.wire.send(message)
        while True:
            other.wire.recv(10)
    except ConnectionClosed as e:
        return e.rcvd and e.rcvd.code


assert closed(b"\1\2") == 1003
# Whoever is still talking hears why it is over, each time.
long = b"\xff\xfe".decode("latin-1") * (1 << 20)
assert [closed(long) for _ in range(20)] == [1009] * 20
# Nobody who is gone, or never reads, is in the way of the others.
dead = [Guest(at) for _ in range(5)]
for d in dead[:3]:
    d.ask(do="rows", of=["volts hub/VBUS"], every=0.005)
    d.wire.socket.close()
for _ in range(100):
    dead[4].wire.send('{"do":"step","seconds":0}')
assert "seconds" in guest.ask(do="step", seconds=0.5)
# There is room for many, not for all, and then again.
many = []
try:
    for _ in range(80):
        many.append(socket.create_connection((u.hostname, u.port), 10))
finally:
    for s in many:
        s.close()
assert "seconds" in guest.ask(do="step", seconds=0.2)
assert get(page) == "HTTP/1.1 200 OK"
print("the door holds")
