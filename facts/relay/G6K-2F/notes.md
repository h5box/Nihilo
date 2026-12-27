coil_most is -: p.3 lists Max. voltage 150% of rated, but Note 3 says instantaneous and p.4 explicitly states it is not a continuous voltage.
amps is 1A (rated DC resistive switching load at 30 VDC and max. switching current, p.3); Rated carry current is 2 A (p.1, p.3).
coil_ohms is measured at 23 C with +/-10% tolerance (p.3 Note 1); pull_in and drop_out are also at 23 C (p.3 Note 2).
The coil is polarized (+ at pin 1, - at pin 8, p.6 TOP VIEW); coil_voltage and coil_ohms vary per order number.
case.csv span (7.8) applies p.6 Note 1 (+/-0.3 mm for each untoleranced value); pitch (2.2) is a reference value in parentheses (3.2 coil-to-contact).
lead_length is - (not printed); 0.3 on the side view (p.6) is the body-to-foot standoff height, not lead thickness.
source.csv combines model and voltage columns per p.2 Note 1; G6K-2F (2.54 mm pitch), -2G, and -2P use different footprints and are omitted, while G6KU-2F-Y shares the G6K-2F-Y case.
Tape packing (-TR) is 900 pcs/reel with a 2-reel (1,800 pcs) MOQ (p.2, p.8); p.8 has a typo calling -TR a prefix instead of a suffix.
UL/CSA ratings (p.9) differ from p.3: 2 A 30 VDC, 0.5 A 60 VDC, 0.3 A 125 VAC at 40 C (6,000 ops); dielectric strength coil-contacts 1,500 VAC, impulse 2,500 V (2x10 us) for -Y.
Source is Omron en-g6k.pdf (K106-E1-11, 0118, -40..70 C); newer Omron/Aratas PDFs were inaccessible (HTTP 403/HTTP2 error), and a Nov 2023 PCN exists for ambient temp.
