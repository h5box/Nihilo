"""One trial on `nihilo step`: the delivered board (a fresh copy of device/, unchanged), its USB port as a pseudo terminal,
and programs that talk to it. The simulation never runs ahead of the clock on the wall; a slow computer makes it slower.
usage: bench.py NAME [+SECONDS:part.stimulus=value[,..]] .. -- step [step ..]
 +T events count from the moment the first mover says "moving"; *T from when the last one after it says so; =T events are absolute simulated seconds
 steps:  run:<tag>:<command>  (PORT is replaced; Enter is pressed at a question that names ENTER)   wait:<tag>   until:[+]<sim s>
         kill9:<tag>   sleep:<wall s>   ask  (reads the board's registers 16..27, number 200, when nobody else talks)   say:<hex bytes>
PATCH="name name" in the environment changes the copy first (tools/patches.py).
A stimulus written ~part.model.value=.. bends a value of the circuit itself (`vary`).
Evidence: evidence/NAME.truth.csv (sim s, wall s, six true angles, VSERVO, STATUS), NAME.bench.txt, NAME.<tag>.txt
"""
import json, mmap, os, pathlib, pty, re, select, shutil, signal, struct, subprocess, sys, termios, threading, time, tty
A = pathlib.Path(__file__).resolve().parent.parent
name = sys.argv[1]; cut = sys.argv.index("--"); events, steps = sys.argv[2:cut], sys.argv[cut + 1:]
d = A / "t" / name
if d.exists(): shutil.rmtree(d)
shutil.copytree(A / "device", d); ev = A / "evidence"
if os.environ.get("PATCH"): subprocess.run([sys.executable, "-I", str(A / "tools/patches.py"), str(d), *os.environ["PATCH"].split()], check=True)
env = dict(os.environ, NIHILO_CACHE=str(A / "cache"), PATH=f"{A/'bin'}:{os.environ['PATH']}", HF_HOME=str(A / "hf"), SIMCLOCK=str(d / "clock.bin"))
(d / "clock.bin").write_bytes(struct.pack("<dd", 0, 0)); cf = open(d / "clock.bin", "r+b"); clock = mmap.mmap(cf.fileno(), 16)
log = open(ev / f"{name}.bench.txt", "w"); truth = open(ev / f"{name}.truth.csv", "w")
truth.write("sim_s,wall_s,pan,lift,elbow,wrist,roll,grip,vservo,status\n"); t0 = time.time(); now = [0.0]; base = [None, None]; movers = [0]
def note(*a):
    line = f"{time.time()-t0:8.2f} (sim {now[0]:7.3f}) " + " ".join(map(str, a)); log.write(line + "\n"); log.flush(); print(line, flush=True)
sim = subprocess.Popen(["nice", "-n", "10", "nihilo", "step"], cwd=d, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, start_new_session=True)
def ask(**k):
    sim.stdin.write((json.dumps(k) + "\n").encode()); sim.stdin.flush()
    while True:
        line = sim.stdout.readline()
        if not line: raise EOFError("nihilo step ended")
        if line.startswith(b"{"): return json.loads(line)
hello = ask(do="keep")
if "protocol" in hello: json.loads(sim.stdout.readline())
master, slave = os.openpty(); tty.setraw(slave); port = os.ttyname(slave); os.set_blocking(master, False)
pending = []
for e in events:
    when, _, what = e.partition(":"); sets = {k: float(v) for k, v in (x.split("=") for x in what.split(","))}
    pending.append([when, sets])
stop = threading.Event(); talk = threading.Lock(); inject = []; answers = bytearray(); mute = [False]; traffic = {"in": 0, "out": 0}
def run_sim():
    first = {"pc.program": 0, "supply.volts": 12, "arm.report": 10}; quiet = 0; heard_arm = b""; slack = time.time() - t0; behind_since = time.time(); s0 = 0.0
    while not stop.is_set():
        try: data = os.read(master, 4096)
        except (BlockingIOError, OSError): data = b""
        with talk:
            if inject and not data: data = inject.pop(0); mute[0] = True
        sets = dict(first); first = {}
        for p in list(pending):
            ref = {"=": 0, "+": base[0], "*": base[1]}[p[0][0]]; at = float(p[0][1:]) + ref if ref is not None else None
            if at is not None and now[0] >= at - 1e-9:
                bent = {k[1:]: v for k, v in p[1].items() if k[0] == "~"}; sets.update({k: v for k, v in p[1].items() if k[0] != "~"}); pending.remove(p); note("SET", p[1])
                if bent: note("VARY", json.dumps(ask(do="vary", values=bent))[:200])
        traffic["out"] += len(data)
        busy = quiet < 4; dt = 0.001 if busy or data else 0.002
        r = ask(do="step", seconds=dt, volts=["VSERVO", "STATUS"], **({"send": {"pc": data.hex()}} if data else {}), **({"set": sets} if sets else {}))
        if "error" in r: note("ERROR", r); break
        now[0] = r["seconds"]; clock[:16] = struct.pack("<dd", now[0], time.time())
        back = bytes.fromhex(r.get("heard", {}).get("pc", "")); quiet = 0 if data or back else quiet + 1
        if back:
            traffic["in"] += len(back)
            if mute[0]: answers.extend(back)
            else:
                try: os.write(master, back)
                except OSError as e: note("nobody reads:", e)
        for n in r.get("notes", []) or []: note("SIM", n)
        extra = {k: v for k, v in r.items() if k not in ("seconds", "heard", "volts")}
        if extra and extra != last_extra.get("x"): last_extra["x"] = extra; note("SIM", json.dumps(extra)[:300])
        heard_arm += bytes.fromhex(r.get("heard", {}).get("arm", ""))
        while b"\n" in heard_arm:
            line, heard_arm = heard_arm.split(b"\n", 1); f = line.decode().split()
            truth.write(",".join([f[0], f"{time.time()-t0:.3f}", *f[1:], f"{r['volts']['VSERVO']:.3f}", f"{r['volts']['STATUS']:.2f}"]) + "\n")
        ahead = (now[0] - s0) - (time.time() - t0 - slack)
        if ahead > 0: time.sleep(ahead)
        elif ahead < -0.1: slack = time.time() - t0 - (now[0] - s0) + 0  # what it is behind it does not catch up
last_extra = {}
th = threading.Thread(target=run_sim, daemon=True); th.start(); note("port", port)
progs = {}
def run(tag, cmd):
    cmd = cmd.replace("PORT", port).split(); out = open(ev / f"{name}.{tag}.txt", "w")
    def say(*a): out.write(f"[wall {time.time()-t0:7.2f} sim {now[0]:7.3f}] " + " ".join(map(str, a)) + "\n"); out.flush()
    pid, fd = pty.fork()
    if pid == 0:
        os.close(master); os.close(slave); os.chdir(d); os.environ.update(env); os.environ["COLUMNS"] = "200"; os.execvp(cmd[0], cmd)
    say("started", *cmd, "pid", pid); done = threading.Event(); progs[tag] = (pid, done)
    def watch():
        text = ""
        while True:
            r, _, _ = select.select([fd], [], [], 0.1)
            if not r:
                if "ENTER" in text: say("|", text.strip()); text = ""; os.write(fd, b"\n"); say("-> Enter")
                continue
            try: data = os.read(fd, 65536)
            except OSError: break
            if not data: break
            text += data.decode(errors="replace")
            while "\n" in text:
                line, text = text.split("\n", 1); line = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", line).strip("\r")
                if m := re.match(r"moving at sim ([\d.]+)", line):
                    movers[0] += 1
                    if base[0] is None: base[0] = float(m[1])
                    else: base[1] = float(m[1])
                if line.strip(): say("|", line)
        _, status = os.waitpid(pid, 0); say("ended with", os.waitstatus_to_exitcode(status)); note(tag, "ended with", os.waitstatus_to_exitcode(status)); done.set()
    threading.Thread(target=watch, daemon=True).start(); note("run", tag, "pid", pid)
def packet(i, code, *data): b = [i, len(data) + 2, code, *data]; return bytes([255, 255, *b, ~sum(b) & 255])
def talk_to(p, wait=0.03):
    answers.clear()
    with talk: inject.append(p)
    t = now[0]
    while now[0] < t + wait: time.sleep(0.002)
    mute[0] = False; return bytes(answers)
WHY = "nothing stop low high current short blocked hot lost garbled fault computer asked bus restart gave_up stuck rating weak contact".split()
def registers():
    a = talk_to(packet(200, 2, 16, 12)); i = a.find(b"\xff\xff\xc8")
    if i < 0 or len(a) < i + 18: return f"no answer ({a.hex()})"
    r = a[i + 5:i + 17]; w = lambda k: r[k] | r[k + 1] << 8
    return f"state {'off run hold sink'.split()[r[0]]}, why {WHY[r[1]]} servo {r[2]}, last why {WHY[r[3]]} servo {r[4]}, knows {r[5]} servos, {w(6)} mV, {w(8)*10} mA, behind {r[10]}"
t_steps = time.time()
try:
    for s in steps:
        kind, _, rest = s.partition(":")
        if kind == "run": tag, _, cmd = rest.partition(":"); run(tag, cmd)
        elif kind == "wait":
            if not progs[rest][1].wait(500): note("gave up waiting for", rest)
        elif kind == "until":
            while True:
                goal = None if rest[0] == "+" and base[0] is None else float(rest.lstrip("+")) + (base[0] if rest[0] == "+" else 0)
                if (goal is not None and now[0] >= goal) or not th.is_alive(): break
                if all(p[1].is_set() for p in progs.values()) and goal is None: note("no program moves"); break
                time.sleep(0.002)
        elif kind == "kill9": os.kill(progs[rest][0], signal.SIGKILL); note("kill -9", rest)
        elif kind == "sleep": time.sleep(float(rest))
        elif kind == "ask": note("BOARD", registers())
        elif kind == "say": note("sent", rest, "->", talk_to(bytes.fromhex(rest)).hex())
    note(f"steps done; base {base[0]}; simulated {now[0]:.2f} s in {time.time()-t0:.1f} s; bytes to the board {traffic['out']}, back {traffic['in']}")
finally:
    for pid, done in progs.values():
        if not done.is_set():
            try: os.kill(pid, signal.SIGTERM)
            except ProcessLookupError: pass
    stop.set(); th.join(5)
    try: sim.stdin.close(); sim.wait(5)
    except Exception: os.killpg(sim.pid, signal.SIGINT)
    truth.close(); log.close()
