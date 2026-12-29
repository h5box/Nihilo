PDF fetched from Farnell mirror (3161504.pdf); monolithicpower.com serves a JS Client Challenge. Tape-and-reel quantity is unstated, so packing is -.
p.7 Pin Functions prints "ANGD" for pin 20 (misprint for "AGND" on p.3 TOP VIEW and p.21 Fig. 4); pins.csv uses AGND.
No ambient operating temperature range is printed (only TJ = -40C to +125C on p.4), so ambient is - in source.csv and limits.csv.
p.4 AMR prints VIN max as 60V (no low bound) and VBS as VSW + 6V (no low bound); EN sink current abs max is 150 uA (6.5 V internal zener clamp, p.14-15).
output_range upper bound is printed as formula "0.9·VIN" (p.4), so most is -.
BIAS (pin 17) takes an optional 3.3V-5.5V supply (p.15), so limits.csv includes operating BIAS. PG (pin 18) is open-drain with no current limit printed.
p.21 Fig. 4 (3.3V@3A) uses L1=10uH, C1=2.2+2.2+0.1=4.5uF, C2=22+22+0.1=44.1uF, C7=0.1uF (BST); p.21 also includes optional D1 (1N4148) from VOUT to BST.
p.15-16: internal 500 us soft-start if SS floats (longer of 500 us and external CSS sets tSS); overload uses foldback (50% current limit and 5% fSW at FB=0V, p.14/p.16).
p.14: EN has no internal pull-up or pull-down; floating status is uncertain (enable_open = -). p.17 has a typo saying "R1 is 10k, and R1 is 4.32k" (R2 is 4.32k per Fig. 4).
p.22 height uses 1.20 mm MAX (seating plane to top); 0.80-1.05 mm is molded body thickness only.
