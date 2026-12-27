Official TI SNAS660D (June 2015, revised May 2021, 51 pp.; Package Option Addendum 9-Nov-2025, Tape & Reel 15-Jul-2026).
LM53601AQDSXRQ1 is the 1-A adjustable, no-spread-spectrum, wettable-flank (WF) version in WSON-10 (DSX); .A plating-only variants are omitted from source.csv; spread-spectrum (L/M/N) and non-WF (U) variants only encode amps/output_voltage in differs.
source.csv and limits.csv ambient use Addendum Op temp (-40C..150C, p. 35, per forms.md §4/§1.3); p. 1 Features lists AEC-Q100 Grade 1 -40C..125C ambient, and Sec. 7.3 (p. 5) gives Tj -40C..150C (no separate AMR Tj max row).
Pin 5 is BIAS (power-in, ADJ version; fixed versions have AGND); BIAS has no row in Sec. 7.3 so operating is - (connects to VOUT, 3.3-6 V nominal, 16 V abs max).
AMR transients: VIN/EN/SYNC/MODE 42 V <=100 ms (<=1% duty); SW -2 V to VIN+2 V <=200 ns (<=0.01% duty); BOOT is -0.3 V to 3.6 V relative to SW (only upper 3.6V fits over-supply).
nRESET max is 1mA from Sec. 7.5 VOL test current (AMR sink current is 8 mA). good_rise is - (only Vreset_UV falling 92/94/97%, Vreset_hyst 1%, and OV window Vreset_OV 105/106.5/110% are printed).
IFB (p. 8) prints LM53600-Q1-ADJ (20 nA typ). Dmax is 76% typ at 2.1 MHz (96% min in frequency foldback; p. 12 prose mentions 77%/97%).
IQ (VIN) is 6.5 uA typ / 16 uA max at 85 C (IB into BIAS is 46/80 uA; total unloaded IQ_VIN is 23 uA at 3.3 V / 30 uA at 5 V). enable_fall is - (VEN_HYST 0.40-0.55 V, VEN_WAKE 0.4 V).
inductor/output_capacitor use the <=4.2 V ADJ row (4.7 uH, 20 uF typ; 10 uF stability min p. 20, max 400 uF warning); >4.2 V uses 6.8 uH and 40 uF. input_capacitor 10 uF (CIN_HF=0.1 uF, 4.7 uF adjacent).
DSX0010A (p. 42/43), DSX0010C (p. 45/46), and DSX0010D (p. 48/49) share identical outline/land dimensions; thermal pad extensions reach 3.4 mm (main pad 2.4 mm).
