"""A guest of the wire, on top of the `websockets` of others."""

import json
import struct

from websockets.sync.client import connect


class Guest:
    def __init__(self, at):
        self.wire = connect(at, open_timeout=60).__enter__()
        self.rows, self.told, self.count, self.pictures = [], [], 0, []
        self.hello = json.loads(self.wire.recv(60))

    def send(self, **request):
        self.count += 1
        self.wire.send(json.dumps(request | {"id": self.count}))
        return self.count

    def take(self, timeout):
        """One message, put where it belongs; an answer is returned."""
        message = self.wire.recv(timeout)
        if isinstance(message, bytes):
            if message[0] == 2:
                _, channels, which, i, seconds, width, height = struct.unpack_from("<BBHIdHH", message)
                assert len(message) == 20 + channels * width * height, message[:20]
                self.pictures.append((which, i, seconds, channels, width, height, message[20:]))
                return None
            kind, zero, rows, count, seconds = struct.unpack_from("<BBHId", message)
            assert (kind, zero) == (1, 0) and len(message) == 16 + 4 * count, message
            self.rows.append((rows, seconds, struct.unpack_from(f"<{count}f", message, 16)))
            return None
        said = json.loads(message)
        if "told" in said:
            assert "id" not in said, said
            self.told.append(said)
            return None
        return said

    def answer(self, number, timeout=60):
        while (said := self.take(timeout)) is None:
            pass
        assert said.pop("id") == number, (said, number)
        return said

    def ask(self, **request):
        return self.answer(self.send(**request))

    def refused(self, **request):
        said = self.ask(**request)
        assert set(said) == {"error"} and said["error"][0]["help"], said
        return said["error"][0]["code"], said["error"][0]["message"]

    def wait(self, what, timeout=10):
        """Until something of this kind has been told."""
        while True:
            for i, said in enumerate(self.told):
                if said["told"] == what:
                    return self.told.pop(i)
            assert self.take(timeout) is None
