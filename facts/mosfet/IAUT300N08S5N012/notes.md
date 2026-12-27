Source: genuine Infineon Rev. 1.2 (2022-04-21) PDF linked from LionCircuits (https://www.lioncircuits.com/parts/IAUT300N08S5N012ATMA2); despite v0100 in the S3 filename, contents are Rev. 1.2.
Order number: p1 prints base type IAUT300N08S5N012 without the ATMA2 packing suffix; packing quantity and ambient temperature range are not stated in this PDF.
Limits: amps and watts are - because p1 specifies only TC=25C (ID=300A bondwire-limited, Ptot=375W), not TA=25C; theta-ja is absent (RthJC max is 0.4 K/W, p2).
volts: p1 Maximum ratings has no VDS row; 80V is taken from V(BR)DSS min in Static characteristics (p2), matching VDS=80V in Product Summary (p1).
case_amps: p3 footnote 1 states the chip can carry 400A at 25C with RthJC=0.4 K/W; case_amps_package is 300A bondwire-limited at TC=25C (p1).
on_ohms_hot is - (no table row warmer than 100C; curve 8 is on p5). Gate-charge conditions on p3 print VDD=40V and VGS=0 to 10V (recorded as vds=40V, vgs=10V).
Package drawing: PG-HSOF-8-1 has no outline or land-pattern drawing in this 9-page PDF, and Infineon's standalone PG-HSOF-8-1 PDF is only on infineon.com (skipped; no similar-part datasheet used).
Minor typos in PDF: p3 "Diode continous forward current" and p6 diagram 11 "characteristicis"; p8 legal page notes published by Infineon Technologies AG (copyright 2020) while footer date is 2022-04-21.
