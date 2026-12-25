"""Asks the firmware of examples/arm-driver on the bare chip what LeRobot and the board's own programs ask.

arm.py OUT.json [PORT]   on Linux a pseudo terminal of `nihilo sim --live` will do as PORT
"""
import json
import sys
import time

BOARD = 200
clock = time.perf_counter


def packet(number, instruction, data=b""):
    body = bytes([number, len(data) + 2, instruction]) + data
    return b"\xff\xff" + body + bytes([~sum(body) & 0xFF])


def port():
    if len(sys.argv) > 2:
        import serial

        return serial.Serial(sys.argv[2], timeout=0)
    from lines import opened

    s = opened()
    s.timeout = 0
    return s


s = port()
said = []


def ask(name, question, want=0, patience=0.1, keep=True):
    """`want` bytes are the whole answer; 0: whatever comes while we wait."""
    s.reset_input_buffer()
    began = clock()
    try:
        s.write(question)
    except Exception as e:
        print(f"{name:44} the board takes no more bytes: {e}, after {clock() - began:.2f} s", flush=True)
        raise SystemExit(1)
    got, first, last = b"", None, None
    while clock() - began < patience:
        data = s.read(4096)
        if data:
            last = clock() - began
            first = first or last
            got += data
            if want and len(got) >= want:
                break
    if keep:
        print(f"{name:44} {round(last * 1e3, 3) if last else '':>8}  {got.hex(' ')}", flush=True)
        said.append(
            {
                "name": name,
                "asked": question.hex(" "),
                "got": got.hex(" "),
                "first_ms": first and round(first * 1e3, 3),
                "last_ms": last and round(last * 1e3, 3),
            }
        )
    return got, last


def read(at, n):
    return packet(BOARD, 2, bytes([at, n]))


def write(at, value):
    return packet(BOARD, 3, bytes([at, value]))


ask("what lay in the pipe", b"", patience=0.3)
ask("ping the board", packet(BOARD, 1), 6)
ask("its model", read(3, 2), 8)
ask("all its registers", read(0, 35), 41)
ask("state, why, servo", read(16, 3), 9)
ask("ping servo 1, which is not there", packet(1, 1), patience=0.05)
ask("the board again", read(16, 3), 9)
s.write(packet(1, 1))
ask("the board while it waits for servo 1", read(16, 3), 9)
ask("gripper: none", write(34, 0), 6)
ask("read it back", read(34, 1), 7)
ask("gripper: 6 again", write(34, 6), 6)
ask("three sockets", write(33, 3), 6)
ask("read it back", read(33, 1), 7)
ask("nine sockets, more than there may be", write(33, 9), patience=0.05)
ask("read it back", read(33, 1), 7)
ask("one socket again", write(33, 1), 6)
ask("registers behind the last one", read(30, 10), patience=0.05)
wrong = bytearray(read(16, 3))
wrong[-1] ^= 1
ask("a wrong sum", bytes(wrong), patience=0.05)
ask("noise and then a question", b"hello\xff\xff" + read(16, 3), 9)
ask("where all six servos are, as LeRobot asks", packet(254, 0x82, bytes([56, 2, 1, 2, 3, 4, 5, 6])), patience=0.05)
ask("the board again", read(16, 3), 9)
ask("a ping to everybody", packet(254, 1), patience=0.25)
ask("the board again", read(16, 3), 9)
ask("stop", write(32, 2), 6)
ask("state, why, servo", read(16, 5), 11)
ask("go on", write(32, 1), 6)
time.sleep(0.5)
ask("state, why, servo", read(16, 5), 11)

times, answers = [], {}
for _ in range(1000):
    got, last = ask("", read(16, 3), 9, keep=False)
    answers[got.hex(" ")] = answers.get(got.hex(" "), 0) + 1
    if last:
        times.append(last * 1e3)
times.sort()
many = {"asked": 1000, "answers": answers}
if times:
    many |= {f"{k}_ms": round(times[min(len(times) - 1, int(len(times) * q))], 3) for k, q in
             (("least", 0), ("middle", 0.5), ("most of 100", 0.99), ("most", 1))}

# As LeRobot leads: 50 times a second goals for six servos and the question where they are; every fifth time the board.
goals = packet(254, 0x83, bytes([42, 2]) + b"".join(bytes([i, 0, 8]) for i in range(1, 7)))
where = packet(254, 0x82, bytes([56, 2, 1, 2, 3, 4, 5, 6]))
s.reset_input_buffer()
led, asked, good, began = 0, 0, 0, clock()
while led < 250:
    s.write(goals)
    s.write(where)
    if led % 5 == 0:
        asked += 1
        s.write(read(16, 3))
    end = began + (led + 1) * 0.02
    got = b""
    while clock() < end:
        got += s.read(4096)
    good += got.count(bytes([0xFF, 0xFF, BOARD, 5, 0]))
    led += 1
ask("all its registers", read(0, 35), 41)
s.close()
result = {"said": said, "a thousand times": many, "led": {"cycles": led, "asked": asked, "answered": good}}
json.dump(result, open(sys.argv[1], "w"), indent=1)
print(many)
print(result["led"])
