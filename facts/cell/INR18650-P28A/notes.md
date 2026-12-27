Source is Molicel's official Product Data Sheet Version 1.3 linked from molicel.com/product/inr-18650-p28a/; no document number or date is printed (PDF metadata date 2023-06-14). An older undated V1 PDF (INR18650P28A-V1-80093.pdf) also remains on molicel.com with different values (min capacity 2600 mAh, max charge 6.0 A, energy density 610 Wh/l and 220 Wh/kg).
The PDF prints the model as INR-18650-P28A (extra hyphen after INR); source.csv keeps INR18650-P28A per list.csv.
The Capacity table gives 2700 mAh min / 2800 mAh typ without stating the discharge rate (rate=-); it still prints 9.56 Wh beside 2700 mAh (unchanged from V1's 2600 mAh).
dc_ohms (DC 10A/1s: 20 mohm) prints no Min/Typ/Max label (unlike AC 1 KHz: 20 mohm Max), so it is recorded under typical.
discharge_curve is read from the 0.56 A curve at 23 C (legend typo: Cut 0ff at 2.5V.) normalized to the curve end (~2850 mAh at 2.50 V); at the rated 2800 mAh, used=100% would be 2.77 V (0..80% differ by <=0.4%).
amps (35 A max) gives no temperature cutoff or continuous/pulse qualification in this sheet; peak-amps and cycles are not tabulated (Cycle Characteristics plot shows 0..500 cycles at 10A/20A ending near ~84%/~79%).
Bare cylindrical steel can cell with no protection circuit or plug; drawing shows H (65.2 mm max) and D (18.6 mm max), so span is left -.
Ambient range is -40 C to 60 C for discharge and 0 C to 60 C for charge; disclaimer notes product is for reference only and prohibited for e-cig/vape use.
