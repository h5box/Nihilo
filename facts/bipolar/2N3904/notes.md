Fetched ON Semiconductor wrapped Fairchild 2N3904 / MMBT3904 / PZT3904 Rev. 1.1.0 (October 2014) from distributor Micros because onsemi.com returns 403 on robots.txt; PDF page 1 is the ON Semiconductor cover sheet so PDF page numbers are printed page + 1.
The ordering table (p. 2) labels 2N3904BU (Bulk 10000) and 2N3904TA/TAR/TF/TFR (Ammo/Reel 2000) all as TO-92 3L, while the PDF includes two TO-92 outlines: leadformed MKT-ZA03FREV3 (p. 9, 2.40-2.80 mm pitch for taped/ammo) and straight-lead MKT-ZA03DREV4 (p. 11, 1.27 mm pitch for bulk 2N3904BU); only 2N3904BU is listed in source.csv and case.csv uses p. 11.
On p. 11, lead_width is the 0.36-0.56 mm width along the lead row (side-view thickness is 0.30-0.52 mm, upper tie-bar reference width 0.79-0.81 mm).
collector_base is Absolute Maximum VCBO = 60 V (p. 3); Electrical Characteristics (p. 4) also gives V(BR)CBO min 60 V at IC = 10 uA.
VBE(on) is only plotted (Fig. 4, p. 5) and not tabulated, so base_voltage is -; no peak collector current (peak-amps) is specified (Note 2 on p. 3 states ratings are steady-state).
hFE, VCE(sat), and VBE(sat) on p. 4 are pulsed measurements (Note 5: pulse width <= 300 us, duty cycle <= 2.0%).
