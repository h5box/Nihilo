"""Puts the seconds since the start before every line of standard input."""
import sys, time
t0 = time.monotonic()
for line in iter(sys.stdin.readline, ""):
    print(f"{time.monotonic()-t0:8.1f} {line}", end="", flush=True)
print(f"{time.monotonic()-t0:8.1f} (end)")
