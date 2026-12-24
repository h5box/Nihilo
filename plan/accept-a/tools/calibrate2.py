"""Drives lerobot-calibrate at a pseudo terminal as a person would who follows the page.
usage: calibrate.py <log> <min seconds since simulation start for the second Enter> <simulation start, epoch s> -- command.."""
import os, pty, re, select, sys, time
log, after, began = open(sys.argv[1], "w"), float(sys.argv[2]), float(sys.argv[3])
cmd = sys.argv[sys.argv.index("--") + 1:]
t0 = time.time()
def say(*a):
    line = f"[{time.time()-t0:7.1f} s | sim began {time.time()-began:6.1f} s ago] " + " ".join(map(str, a))
    print(line, flush=True); print(line, file=log, flush=True)
pid, fd = pty.fork()
if pid == 0:
    os.environ["COLUMNS"] = "200"; os.execvp(cmd[0], cmd)
say("started:", " ".join(cmd))
text, entered, table, changed, last_tab = "", 0, {}, time.time(), 0
while True:
    r, _, _ = select.select([fd], [], [], 0.5)
    if r:
        try: data = os.read(fd, 65536)
        except OSError: break
        if not data: break
        text += data.decode(errors="replace")
        while "\n" in text:
            line, text = text.split("\n", 1)
            line = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", line).strip("\r")
            m = re.match(r"(\w+)\s+\|\s+(-?\d+)\s+\|\s+(-?\d+)\s+\|\s+(-?\d+)", line)
            if m:
                name, lo, pos, hi = m[1], int(m[2]), int(m[3]), int(m[4])
                if table.get(name) != (lo, hi): table[name] = (lo, hi); changed = time.time()
                if name == "gripper" and time.time() - last_tab > 2: last_tab = time.time(); say("table", table)
            elif line.strip() and not line.startswith("----") and not line.startswith("NAME"): say("|", line)
        if text and "ENTER" in text and entered == 0:
            say("|", text.strip()); text = ""; os.write(fd, b"\n"); entered = 1; say("-> Enter (first question)")
    moved = table and all(hi - lo > 200 for lo, hi in table.values())
    if entered == 1 and moved and time.time() - changed > 15 and time.time() - began > after:
        os.write(fd, b"\n"); entered = 2; say("-> Enter (MIN and MAX moved, then unchanged for 15 s)", table)
_, status = os.waitpid(pid, 0)
say("ended with", os.waitstatus_to_exitcode(status))
