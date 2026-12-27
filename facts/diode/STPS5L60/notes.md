Source: genuine STMicroelectronics DS2741 Rev 5 (Jan 2020) fetched from docs.rs-online.com (st.com skipped per README).
Order numbers (p.14): only STPS5L60S (SMC) kept; STPS5L60UFN (SMB Flat Notch), STPS5L60U (SMB), STPS5L60RL and STPS5L60L (DO-201AD) excluded (other packages).
source.csv ambient is - (no operating ambient range listed; Table 1 gives Tstg -65C..150C and Tj max 150C only; junction low end is -).
watts and theta-ja are -: Ptot at 25C ambient is absent (PARM=144W at 10us/125C is avalanche); Table 2 Rth(j-a)=75C/W is DO-201AD only, not SMC (Fig 13 p.6 SMC curve only: ~90C/W at 1cm2 to ~70C/W at 5cm2).
forward (p.2): Table 3 at Tj=25C, IF=5A gives 0.47V typ / 0.52V max (p.1 headline 0.42V is at Tj=125C).
forward_curve is -: Fig 9 and Fig 10 (p.5) have no Tj=25C typical curve (only Tj=25C max and Tj=125C typ/max).
reverse_curve (Fig 7 p.5): digitized at VR=12V (60V/5) via pixel overlay (0.011mA at 25C, 3.1mA at 100C; curves at 60V hit 10mA/40mA matching Table 3).
capacitance is -: Fig 8 (p.5) is curve-only with no table value. theta_jl uses Table 2 Max. value column (15C/W for SMC). height is -: Fig 19/Table 6 (p.11) print body height A1 (1.90..2.45mm) and standoff A2 (0.05..0.20mm) separately without total board-to-top height.
