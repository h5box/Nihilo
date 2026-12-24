"""Starts `nihilo sim <scenario> --live` at a terminal of its own, presses Ctrl-C there after some seconds and looks what is left.
usage: ctrl_c.py DIR SCENARIO SECONDS"""
import os, pathlib, pty, select, signal, subprocess, sys, time
A = pathlib.Path(__file__).resolve().parent.parent; d = A / sys.argv[1]; os.environ.update(NIHILO_CACHE=str(A / "cache"), PATH=f"{A/'bin'}:{os.environ['PATH']}")
t0 = time.time(); pid, fd = pty.fork()
if pid == 0: signal.signal(signal.SIGINT, signal.SIG_DFL); os.chdir(d); os.nice(10);  # as a shell at a terminal starts it; a script in the background hands on "ignore"
if pid == 0: os.execvp("nihilo", ["nihilo", "sim", sys.argv[2], "--live"])
def below(p): return subprocess.run(["ps", "-o", "pid=,comm=", "--ppid", str(p)], capture_output=True, text=True).stdout.split("\n")[:-1]
text = b""; pressed = None; kids = []
while True:
    r, _, _ = select.select([fd], [], [], 0.1)
    if r:
        try: b = os.read(fd, 65536)
        except OSError: break
        if not b: break
        text += b
    if pressed is None and b"a serial port" in text and time.time() - t0 > float(sys.argv[3]):
        kids = below(pid); pressed = time.time(); os.write(fd, b"\x03")
    if pressed and time.time() - pressed > 20: print("still alive 20 s after Ctrl-C"); os.kill(pid, signal.SIGTERM); break
_, st = os.waitpid(pid, 0); end = time.time()
print(text.decode(errors="replace").replace("\r", "").strip()); print(f"\nCtrl-C {pressed - t0:.1f} s after the start; ended {end - pressed:.2f} s later with status {os.waitstatus_to_exitcode(st)}")
def alive(p):
    try: return open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()[0] != "Z"
    except OSError: return False
print("its programs before:", kids); left = [k.split()[0] for k in kids]
while any(alive(p) for p in left) and time.time() - end < 30: time.sleep(0.01)
print(f"the last of them ended {time.time() - end:.2f} s after nihilo itself" if not any(alive(p) for p in left) else "STILL RUNNING 30 s later")
l = d / "build/live/pc"; print("link build/live/pc:", "gone" if not l.is_symlink() else f"left, points to {os.readlink(l)}, which {'exists' if l.exists() else 'does not exist'}")
