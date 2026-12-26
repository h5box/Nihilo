Source is Farnell PDF 4830128.pdf: PCN SYST-14SYQE737 (16-Nov-2026, pages 1-4) followed by Microchip DS20006006D (pages 5-29, printed pages 1-25); page numbers in these files are PDF viewer pages.
Orderable SOT-23-5 (M5) numbers come from the PCN Affected CPN list (pages 3-4); DS20006006D only gives a Product Identification System key and six examples (page 27), and does not define the -T5 reel quantity (packing=-).
Pages 1 and 25 state Revision D updated the Product Identification System to include obsolete devices, but no obsolete device list appears on page 27.
No ambient operating temperature range is printed; -40C to +125C is explicitly stated as junction temperature (TJ) on pages 7, 9, and 27, so ambient is -.
Temperature Specifications (page 9) lists TJ(MAX) as -40C to +150C (used for junction_most) and operating TJ as -40C to +125C, while Equation 4-3 (page 14) writes TJ(MAX) = 125C for continuous power dissipation.
Thermal shutdown is mentioned on pages 5, 7, and 14 without a threshold or hysteresis temperature; no VOUT absolute maximum rating, reverse-current statement, or UVLO is given.
MIC5501-3.0YM5-T5 and MIC5501-3.0YM5-TR share the SOT-23-5 package (page 4) but omit auto-discharge and the internal EN pull-down resistor (pages 7, 13-14, 27).
DS20006006D-page 10 also warns that the MIC5501/2/3/4 are not suitable for RF transmitter systems.
