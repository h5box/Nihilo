"""One trial: a fresh copy of device/ with a scenario of ours, the live simulation, and programs that talk to its port.
usage: trial.py NAME SCENARIO_FILE -- step [step ..]
A step is  run:<tag>:<command>      starts a program at a pseudo terminal (PORT is replaced), Enter is pressed when it asks for ENTER
           wait:<tag>               waits until that program has ended
           until:<sim seconds>      waits until the simulation is there
           kill9:<tag>              kill -9 of that program
           sleep:<seconds>          of the clock on the wall
Evidence: evidence/NAME.sim.txt (all lines of the simulation), NAME.truth.csv (sim s, wall s, six true angles), NAME.<tag>.txt
"""
import mmap, os, pathlib, pty, re, select, shutil, signal, struct, subprocess, sys, threading, time
A = pathlib.Path(__file__).resolve().parent.parent
name, scenario = sys.argv[1], sys.argv[2]; steps = sys.argv[sys.argv.index("--") + 1:]
d = A / "t" / name
if d.exists(): shutil.rmtree(d)
shutil.copytree(A / "device", d)
extra = pathlib.Path(scenario).read_text(); scen = re.findall(r"^scenario (\S+)", extra, re.M)[-1]
with open(d / "hw/main.nhl", "a") as f: f.write("\n" + extra)
env = dict(os.environ, NIHILO_CACHE=str(A / "cache"), PATH=f"{A/'bin'}:{os.environ['PATH']}", HF_HOME=str(A / "hf"), SIMCLOCK=str(d / "clock.bin"))
(d / "clock.bin").write_bytes(struct.pack("<dd", 0, 0)); cf = open(d / "clock.bin", "r+b"); clock = mmap.mmap(cf.fileno(), 16)
ev = A / "evidence"; simlog = open(ev / f"{name}.sim.txt", "w"); truth = open(ev / f"{name}.truth.csv", "w")
truth.write("sim_s,wall_s,pan,lift,elbow,wrist,roll,grip\n"); t0 = time.time(); port = None; now = [0.0]; paces = []
sim = subprocess.Popen(["nice", "-n", "10", "nihilo", "sim", scen, "--live"], cwd=d, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
def pump():
    global port
    for line in sim.stdout:
        w = time.time() - t0
        m = re.search(r"arm: ?([\d.]+)((?: -?[\d.]+){6})\s*$", line)
        if m:
            now[0] = float(m[1]); clock[:16] = struct.pack("<dd", now[0], time.time())
            truth.write(f"{m[1]},{w:.3f},{','.join(m[2].split())}\n"); continue
        simlog.write(f"{w:8.2f} (sim {now[0]:7.3f}) {line}"); simlog.flush()
        if (m := re.search(r"is (/dev/pts/\d+)", line)): port = m[1]
        if (m := re.search(r"at ([\d.]+) times the pace", line)): paces.append(float(m[1]))
th = threading.Thread(target=pump, daemon=True); th.start()
def die(*_): 
    if sim.poll() is None: os.killpg(sim.pid, signal.SIGINT)
progs = {}
def run(tag, cmd):
    cmd = cmd.replace("PORT", port).split(); log = open(ev / f"{name}.{tag}.txt", "w")
    def say(*a):
        log.write(f"[wall {time.time()-t0:7.2f} sim {now[0]:7.3f}] " + " ".join(map(str, a)) + "\n"); log.flush()
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(d); os.environ.update(env); os.environ["COLUMNS"] = "200"; os.execvp(cmd[0], cmd)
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
                if line.strip(): say("|", line)
        _, status = os.waitpid(pid, 0); say("ended with", os.waitstatus_to_exitcode(status)); done.set()
    threading.Thread(target=watch, daemon=True).start()
try:
    while port is None or not re.search("a serial port", (ev / f"{name}.sim.txt").read_text()):
        if sim.poll() is not None: print((ev / f"{name}.sim.txt").read_text()); sys.exit("the simulation did not start")
        if time.time() - t0 > 240: sys.exit("no port")
        time.sleep(0.05)
    print(f"port {port} after {time.time()-t0:.1f} s", flush=True)
    for s in steps:
        kind, _, rest = s.partition(":")
        if kind == "run": tag, _, cmd = rest.partition(":"); run(tag, cmd)
        elif kind == "wait":
            if not progs[rest][1].wait(400): print("gave up waiting for", rest)
        elif kind == "until":
            while now[0] < float(rest) and sim.poll() is None: time.sleep(0.005)
        elif kind == "kill9": os.kill(progs[rest][0], signal.SIGKILL); simlog.write(f"{time.time()-t0:8.2f} (sim {now[0]:7.3f}) kill -9 {rest}\n"); print("kill -9", rest, "at sim", now[0])
        elif kind == "sleep": time.sleep(float(rest))
    print(f"steps done at sim {now[0]:.2f} s, wall {time.time()-t0:.1f} s; pace " + (f"{min(paces):.2f}..{max(paces):.2f}" if paces else "kept"))
finally:
    for pid, done in progs.values():
        if not done.is_set():
            try: os.kill(pid, signal.SIGTERM)
            except ProcessLookupError: pass
    die(); 
    try: sim.wait(10)
    except subprocess.TimeoutExpired: os.killpg(sim.pid, signal.SIGKILL)
    th.join(5); truth.close(); simlog.close()
