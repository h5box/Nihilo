Datasheet SBOS437K covers INA210-INA215 (versions A, B, C) in SC70-6 (DCK) and UQFN-10 (RSW). Package Option Addendum is dated 5-Mar-2026; DCK0006A drawing is 4214835/D 11/2024.
RthetaJA contradiction: Section 5.4 Thermal Information (p.5) gives 227.3 C/W for DCK (SC70-6), whereas Section 5.5 Electrical Characteristics (p.7) lists 250 C/W; 227.3 C/W used per rule 3.
RthetaJC(bot) is N/A on p.5 (RthetaJC(top) is 79.5 C/W).
PSRR (p.6) is printed as ±0.1 uV/V typ, ±10 uV/V max (RTI, VS=2.7-18V, VIN+=18V), so rejection is `-` with values noted.
No fixed sense_range is specified in Electrical Characteristics (p.1/p.13 mention 10 mV full-scale as low-offset capability and 60 mV example at 3.3 V; gain error is tested at ±5 mV).
No shutdown/enable pin (p.16). When powered off, ~1 MOhm paths remain from inputs to OUT and REF (bias_when_off not tabulated).
Absolute max differential input (VIN+)-(VIN-) is -26 V to 26 V; input current into any terminal max 5 mA (p.4). Version A has ±2 kV HBM ESD; B/C have ±3.5 kV HBM and transient-hardened inputs (p.19).
Internal input resistors RINT (Table 6-1, p.15: 20 kohm for INA213, 10 kohm for INA214) have ±30% tolerance (p.14).
Quiescent current is 65 uA typ / 100 uA max at 25C, and 115 uA max over -40C..125C (p.7); rule 6c uses 65 typ and 115 most.
In source.csv, TI `.A`, `.B`, and `G4` plating variants are omitted; obsolete `CIDCKT`/`BIDCKT` entries have `-` packing.
