Datasheet covers SN65HVD230/231/232 (SLOS346O); values are for SN65HVD230 only (note p6 RθJA=76.8 vs 101.5C/W for 231/232). Added SN65HVD230D, SN65HVD231D/DR (`modes=sleep`), SN65HVD232D/DR (`modes=none`); excluded `.A`/`G4` variants (p36).
Typo on p4 Table 6 prints `40°C to 85°C` (missing minus sign); §8.3 (p6) and p36 Addendum give `-40°C to 85°C`.
`Vref` (pin 5, VCC/2 split-term reference, ±50uA max, p9/p20) is `power-out` per §3. `RS` (pin 8) selects high-speed, slope-control (10-100kohm), or standby (`modes=standby`).
`esd-bus` is `-` (no IEC 61000-4-2 rating); §8.2 (p6) lists HBM ±16000V on CANH/CANL/GND, ±4000V all pins (`esd-hbm=4000V`), CDM ±1000V.
§8.1 (p5) lists transient ±25V (15us, 100ohm, Fig 24) on CANH/CANL, not steady-state; no differential CANH-CANL abs max (`VID=-6..6V` is in §8.3); no `watts` or `junction` limit; `RS`/`Vref` absent from §8.1.
`operating`: CANH/CANL use separate-pin -2.5V..7.5V (common-mode -2V..7V is `common_range`). `max` uses §8.3 smaller IOH/IOL: R=8mA, CANH/CANL=40mA (driver IOL=48mA; §8.1 R IO abs max ±11mA).
`recessive_difference` uses No-load row (-0.5,-0.2,0.05V); 60ohm row is -120,0,12mV (p7). `current_dominant` (10/17mA) is measured with no load (60ohm not printed, p7).
`receiver_threshold` spans VIT- min (500mV, typ 650mV) to VIT+ max (900mV, typ 750mV, p7). `bus_leakage=350uA` is max magnitude at VCC=0V (100..350uA at 7V; -100..-20uA at -2V, p7).
Driver tPLH (35/85ns) is rec->dom (`VOD(R)->VOD(D)`, Fig 21 p14) and tPHL (70/120ns) is dom->rec; high-speed V(Rs)=0V row used (p8). `loop_delay` uses `t(LOOP1)` rec->dom 70/115ns (`t(LOOP2)` 100/135ns, p8).
`D` pull-up 100kohm from Fig 27 (p18); both `D` and `RS` show VCC pull-up current sources on p1. `RS` `input_current=450uA` from I(Rs)=-450..0uA (p9); `RS` `input_low=1.2V` from p20/Table 2 (p23).
