Used TI SBVS235C (October 2014, Revised July 2019; 40 pages including 10-Dec-2020 Package Option Addendum and DBV0005A rev F 06/2021 drawing).
source.csv lists all 20 DBV (SOT-23-5) orderables; DQN (X2SON) orderables are omitted per forms.md §2.
limits.csv ambient (-40..125 C) comes from Op Temp in the Package Option Addendum (pp. 26–28) per forms.md §4; p. 5 lists TJ only (-40..125 C operating, -40..150 C AMR, -65..160 C storage).
output_tolerance uses -40..125 C (-1.4%..1.4%); at 25 C it is -1%..1%. Dropout uses VOUT=3.3 V, -40..125 C (125 mV typ, 270 mV max; -40..85 C max is 220 mV).
line_regulation test condition is VIN(nom) to VIN(nom)+1 V (with VIN(nom)=VOUT(nom)+0.5 V for 3.3 V, i.e. 3.8..4.8 V); load_regulation uses DBV package (25 mV typ).
Capacitor-free architecture: neither CIN nor COUT is required for stability; p. 16 recommends 0.1–1 uF CIN (if source Z > 0.5 ohm) and up to 100 uF COUT (0.1 uF+ for dynamic response).
EN pin has no internal pulldown (p. 14). p. 14 warns intrinsic PMOS body diode conducts if VOUT > VIN. ESD CDM is ±500 V.
DBV (SOT-23-5) has no exposed pad: RθJC(bot) is N/A on p. 5 (theta_jc_bottom = -); RθJC(top) = 151.5 C/W, ψJB = 54.8 C/W, ψJT = 31.4 C/W.
PDF includes both DBV0005A rev E (09/2019, pp. 34–36) and rev F (06/2021, pp. 37–39); case.csv cites the newer rev F (identical dimensions).
