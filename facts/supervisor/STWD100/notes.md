source.csv differs: STWD100NYWY3F is SOT23-5, open-drain (N), non-automotive, tWD=1.6 s (Y). Other SOT23-5 order codes in Table 7 (p17) differ in watchdog timeout (W: 6.3ms, P: 3.4ms, X: 102ms); automotive grade (Y prefix) has no supervisor item, so STWD100YNYWY3F has differs=- (and STWD100YNWWY3F has tWD min 5.1 ms vs 4.3 ms for STWD100NWWY3F, p13).
STWD100PYW83F (push-pull, SC70-5/SOT323-5) is omitted from source.csv because it is in another package.
On STWD100xP variants, tPW = tWD = 3.4 ms (min 10 us, max tWD, p5/p18) follows from selecting the P device version.
limits.csv: Table 2 (p11) gives VIO = -0.3 V to VCC + 0.3 V (updated in Rev 11, p19), mapped to over-supply=0.3V with counts_from=VCC; §3.2 text (p5) separately says open-drain nWDO pull-up can connect up to 6 V.
limits.csv max for nWDO: no IO in Table 3, so took highest-supply VOL test current ISINK=3.2 mA at VCC>=4.5 V (p12 Table 4); line 1 is 1.2 mA at VCC>=2.7 V, and Table 2 abs max IO is 20 mA.
values.csv valid_from uses VSTART (1.9/2.2/2.7 V, p13 Table 4), when the watchdog timer starts counting.
values.csv glitch is - (no supply/sense dip glitch spec); Table 4 lists 100 ns typ glitch rejection on nEN (p12) and WDI (p13).
No recommended land pattern drawing is included for SOT23-5, so all land_* fields in case.csv are -.
Table 7 (p17) prints packing "Tape and reel" without reel quantity, so packing is -.
