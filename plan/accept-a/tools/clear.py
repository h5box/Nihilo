"""What the page calls "a program writes 1 into register 32" of number 200. usage: clear.py PORT [value]"""
import sys, rustypot
c = rustypot.Sts3215PyController(sys.argv[1], 1000000, 0.1); v = int(sys.argv[2]) if len(sys.argv) > 2 else 1
print("before: state, why, servo", list(c.read_raw_data(200, 16, 3)), flush=True); print("write", v, "->", c.write_raw_data(200, 32, [v]), flush=True); print("after: state, why, servo", list(c.read_raw_data(200, 16, 3)), flush=True)
