Datasheet SDLS966M (May 2023; package addendum dated 9-Nov-2025, 36 pp.). Other packages (DGS/VSSOP-20, RKS/VQFN-20) and LSF0108PWR.A plating duplicate omitted in source.csv.
Contradiction on min Vref_B - Vref_A gap: Table 6.3 fn.(1) (p.5) says 0.6 V, while Table 9-2 (p.14), Sec. 9.2.1.1.2 (p.14), and Table 10-1 (p.20) state Vref_B >= Vref_A + 0.8 V (1.0 V rec.); p.20 notes no power-sequence timing requirement.
Pass-transistor translator (drives=pass): EN must be tied directly to Vref_B and pulled up via 200 kohm to VCCB (0.1 uF filter cap rec.), NOT driven directly by push-pull output. In switch mode (EN-Switch, p.5), EN=1.5..5.5 V.
limits.csv max=64 mA is recommended I_PASS (p.5); abs max continuous channel current is 128 mA, I_IK=-50 mA (V_I<0), T_stg=-65..150 C, CDM=1000 V. No total watts printed.
Thermal PW (TSSOP-20, p.6): R_thetaJA=108.8, R_thetaJB=61.8, R_thetaJC(top)=45.7 (no exposed pad, so theta_jc_bottom=-), psi_JT=10.4, psi_JB=61.1 C/W.
pass_ohms (p.6) prints 15 TYP-only R_ON rows (3..15 ohm across Vref_A=0.65..3.3 V, Vref_B=1.8..5 V); first printed row is 5 ohm.
supply_current_a/b are - because p.6 prints one combined I_CC row (0.002 min / 0.05 typ / 1.5 max uA at Vref_B=V_EN=5.5 V, Vref_A=4.5 V).
data_rate >100 Mbps open-drain (30 pF, 250 ohm pull-up, p.10); p.1 lists up to 100 MHz up / >100 MHz down (<=30 pF) and 40 MHz (50 pF). delay=0.9 ns typ (first Table 6.7 row, sim only, 0.9..2.2 ns across 15..50 pF).
input_capacitance: C_IO(off)=4 typ / 6 max pF (first row, V_EN=0 V); C_IO(on)=10.5/12.5 pF (V_EN=3 V); C_I(EN)=40 pF typ.
