Used official International Rectifier PD60147-P (2001-05-15, IR acquired by Infineon); Mouser/Farnell rev.U/V PDFs timed out or reset, so PbF/reel packing qty is absent here (-).
Abs max (p2) upper bounds are encoded in over-supply (low=-); lower relative bounds omitted there: VS min VB-25 V, HO min VS-0.3 V, VSS min VCC-25 V, HIN/LIN/SD min VSS-0.3 V. Rec. op. (p2) pin-referenced bounds set to -: VB VS+10..VS+20 V, HO VS..VB, LO max VCC, VDD VSS+3..VSS+20 V (p1 Features says 3.3..20 V), HIN/LIN/SD VSS..VDD; VSS Note 2 limits min to -VDD when VDD<5 V.
p5 labels two separate drawings "Figure 3" and draws an active-low bar on SD in "Shutdown Waveform Definitions", contradicting p4 block diagram and p5 Fig 1 where SD is active-high.
p3 also lists logic quiescent current IQDD = 15 uA typ / 30 uA max, shutdown propagation delay tsd = 110 ns typ / 140 ns max, and IIN- = 1.0 uA max at VIN=0 V.
p1 calls it a high-and-low-side driver with independent HIN/LIN inputs and no interlock or dead-time (closest arrangement word: half-bridge); p1 notes Schmitt inputs with pull-down, but no hysteresis thresholds or resistor ohms are printed.
p15 provides the 16-lead SOIC wide-body outline (01-6015 / MS-013AA, controlling dim mm) with no recommended land pattern.
p2 gives max TJ = 150 C with no min TJ, and allowable dVS/dt = 50 V/ns; no ESD rating is printed in PD60147-P.
