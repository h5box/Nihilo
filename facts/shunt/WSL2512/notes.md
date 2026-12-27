Datasheet covers WSL0603-WSL2816 (Document 30100, Rev. 20-Nov-2026); the three listed WSL2512 numbers follow the key on p. 1.
Example part WSL25124L000FEA on p. 1 (0.004 ohm) belongs to a different terminal/pad size group (0.001-0.0049 ohm) and is omitted from source.csv.
Two case variants in case.csv: WSL2512-0R007 (0.007-0.5 ohm: R0100, R0150) and WSL2512-0R005 (0.005-0.0069 ohm: 5L000) differ in T, a, and l (p. 2).
case.csv uses the mm values in parentheses with ±0.254 mm tolerance expanded; terminals span full chip width W (no separate lead_width).
source.csv packing (reel 2000) comes from p. 3 (EA code, 2000 pcs/reel); p. 1 notes non-standard EB = 1000 pcs/reel.
drift uses component TCR including copper terminals (-55C to +155C), not element alloy TCR (< 20 ppm/C, p. 2).
Power rating (1.0 W at 70 C ambient) holds in full for all three parts; derating above 0.1 ohm to 80% at 0.5 ohm (p. 1, note 2) does not apply.
Short-time overload and pulse capability (p. 3) are not printed numerically in this revision; the sheet points to Vishay's online calculator / Joule Wizard.
Maximum working voltage is given as (P x R)^1/2 (p. 2, note 4: not voltage sensitive, limited by power/energy).
Page 1 header suggests WSLP for higher current and notes WSL marking removal effective March 1, 2023.
