Official onsemi datasheet MMBT2222LT1/D Rev. 13 (September 2026; Revision History p.7 notes -NC OPNs added 9/4/2026). Package outline is Case 318 Issue AV (01 DEC 2026, 98ASB42226B, p.8-9).
source.csv lists all 10 SOT-23 OPNs on p.6; S prefix denotes automotive AEC-Q101/PPAP (* footnote omitted from OPNs). MMBT2222L differs from MMBT2222AL in VCEO 30 V, VCBO 60 V, VEBO 5.0 V (plus VCE(sat), VBE(sat), fT, Cibo, switching).
watts=225mW and theta-ja=556C/W use the FR-5 Board (Note 1, 1.0x0.75x0.062 in, p.1) as the standard PCB board (first row, lowest watts, worst RthetaJA), matching BC807L/MMBTA42L/MMBT2907AL/BC817L/BZX84L. Note 2 (Alumina Substrate, 0.4x0.3x0.024 in, smaller ceramic area) gives 300 mW and 417 C/W.
gain (hFE, p.2): IC=10 mA, VCE=10 V uses TA=25 C row (min 75); TA=-55 C row (MMBT2222A only) gives min 35. IC=150 mA uses first row VCE=10 V (100..300); VCE=1.0 V row gives min 50. IC=500 mA uses MMBT2222A row (min 40, not 30).
base_voltage (VBE(on)) is - because no table row exists (only Fig. 13 curve on p.5).
Switching characteristics on p.3 (MMBT2222A only): td<=10 ns, tr<=25 ns (VCC=30 V, VBE(off)=-0.5 V, IC=150 mA, IB1=15 mA); ts<=225 ns, tf<=60 ns (VCC=30 V, IC=150 mA, IB1=IB2=15 mA).
case.csv pitch=0.95 mm per forms.md SOT-23 rule (matches footprint 0.95 PITCH on p.8; table e between pins 1 and 2 is 1.78/1.90/2.04 mm). land_centres and land_inner are not printed (-).
Note: lead_length uses foot length L (0.30/0.43/0.55 mm); L1 (0.35/0.54/0.69 mm) is overall lead protrusion from body edge.
