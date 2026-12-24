"""Runs a command at a pseudo terminal, stamps its lines and presses Enter once at each question that names ENTER.
usage: enter.py <log> -- command.."""
import os, pty, re, select, sys, time
log = open(sys.argv[1], "w"); cmd = sys.argv[sys.argv.index("--") + 1:]; t0 = time.time()
def say(*a):
    line = f"[{time.time()-t0:7.2f}] " + " ".join(map(str, a)); print(line, flush=True); print(line, file=log, flush=True)
pid, fd = pty.fork()
if pid == 0:
    os.environ["COLUMNS"] = "200"; os.execvp(cmd[0], cmd)
say("started", os.path.basename(cmd[0]), *cmd[1:], "pid", pid); text = ""
while True:
    r, _, _ = select.select([fd], [], [], 0.2)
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
_, status = os.waitpid(pid, 0); say("ended with", os.waitstatus_to_exitcode(status))
