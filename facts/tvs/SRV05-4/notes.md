Used Semtech International AG datasheet Revision 01/18/2008 (13 pages) mirrored at docs.rs-online.com; semtech.com links a 2018-12-15 datasheet on semtech.my.salesforce.com, whose robots.txt disallows automated access (Disallow: /).
Ordering Information (p.13) lists SRV05-4.TCT (Pb free, reel 3000, 7 inch) and SRV05-4.TC (SnPb, reel 3000, 7 inch); SRV05-4.TC is omitted per forms.md s.2 as it differs only in lead finish. Marking code: V05.
ambient in source.csv is `-`: p.2 Absolute Maximum Rating prints Operating Temperature TJ = -55 to +125 C (TSTG = -55 to +150 C). The p.3 derating curve plots % of Rated Power vs TA from 25 C (100%) to 125 C (20%).
Pin 2 is named GND (ground symbol on p.1/p.5, "negative reference (REF1)" connected to ground plane); pin 5 is REF2 (positive reference, tied to VCC, 100 kOhm to VCC, or NC per p.5). Data pins from p.5 schematics: 1=I/O1, 6=I/O2, 3=I/O3, 4=I/O4.
IEC 61000-4-2 ESD rating is 8 kV contact and 15 kV air (p.1/p.2); IEC 61000-4-4 EFT is 40 A (5/50 ns, p.1).
Junction capacitance between I/O pins (not line-to-ground) is 1.5 pF typ at VR = 0 V, f = 1 MHz (p.2).
No values are printed for steady-state watts, theta-ja, esd-hbm, or dynamic_ohms.
