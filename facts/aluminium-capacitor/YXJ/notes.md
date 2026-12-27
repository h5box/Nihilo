rubycon.co.jp robots.txt disallows /wp-content/uploads/*.pdf$, so this uses Rubycon's signed spec sheet hosted by LCSC (DRAWING No. REE-039612, Issue 2, 3 Dec 2012).
Misprint: PDF p.2 (Revisions) footer prints DRAWING No. REE-037612 instead of REE-039612 on p.1.
No full order numbers are printed in the tables (only the numbering key on PDF p.3), so source.csv lists only the 4 parts from the list.
leakage uses I=0.01CV or 3 uA (PDF p.4 / 2/9); the text says "measured at following time" but omits the wait duration, so after=-.
esr and esr_cold hold impedance (OHM MAX) at 100 kHz at +20 C and -10 C (PDF pp.10-11); 120 Hz ratios on p.5 (25/35/100 V): Z(-25C)/Z(+20C)=2, Z(-40C)/Z(+20C)=3.
ripple_factor depends on voltage and capacitance (PDF p.8 / 6/9); ambient temp coefficients are 105 C: 1.0, 85 C: 1.7, <=65 C: 2.1.
life is load life test duration at 105 C with +72/-0 h tolerance (PDF p.6 / 4/9); vent is provided on diameter >= 6.3 mm only (PDF p.3 / 1/9), so 25YXJ100M5X11 has vent=no.
height is L+alpha MAX (alpha=1.5 for L<=16, alpha=2.0 for L>=20; PDF p.9 / 7/9). leads_down is 15 mm min for the shorter lead; the longer (+) lead is 4 mm min longer (19 mm min).
No PCB hole diameter is recommended in this document.
