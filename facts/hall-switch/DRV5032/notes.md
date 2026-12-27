Primary source is TI datasheet SLVSDC7H (April 2017, revised December 2024, 40 pages); Package Option Addendum (p.24-25) is dated 30-Sep-2026 and Tape/Reel (p.27-29) is dated 12-Nov-2026.
source.csv lists the 6 active SOT-23 (DBZ) orderables (DRV5032FADBZR first); excluded are .A plating/lead-finish variants, 4 obsolete DBZT rows (DU/FA/FB/ZEDBZT, qty -), and all DMR/LPG package rows.
differs compares each active DBZ part against FADBZR (4.8 mT max, omnipolar, push-pull, 20 Hz) using TI Table 7-3.2 maximum threshold values (AJ 9.5 mT open-drain; DU 3.9 mT unipolar; FB 5 Hz; FC open-drain; ZE 63 mT open-drain).
supply_current is 2.3 uA typ at vcc=5V (highest supply printed on p.5, no max specified); at vcc=3V it is 1.6 uA typ / 3.5 uA max, and at vcc=1.8V it is 1.3 uA typ.
operate/release are printed with ± on p.6 (±1.5/±3/±4.8 mT, ±0.5/±1.5/±3 mT); signs are omitted per forms.md §1.4 (south pole is positive).
startup_time (tON, 55/100 us) on p.5 cites "Figure 8-7", a misprint for Figure 7-7 (Timing Diagram) on p.14; Figure 8-7 on p.21 is Layout Examples.
watts, theta_jc_bottom (only RθJC(top)=128 C/W is printed; SOT-23 has no bottom pad), and thermal shutdown items are - (absent). ambient is -40C..85C while junction max is 105C.
case=SOT-23-3 follows DBZ0003A (4214838/F 08/2024, p.30-31); span (2.10..2.64 mm) and body_along (2.80..3.04 mm) supersede p.1 nominal 2.92x2.37 mm. land_outer and land_inner are - (not printed).
