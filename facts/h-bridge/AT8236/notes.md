Source is Hangzhou Zhongke Microelectronics (icofchina.com) document AT8236-S409-V1.1 served by LCSC (C2827823); no publication date is printed.
AT8236N is also listed on p1: it replaces pin 4 (VREF) with open-drain nFAULT and fixes internal VREF at 3.3 V (p6).
Page 1 headlines 4 A continuous and 6 A peak output current, while Recommended Operating Conditions (p3) lists 3 A continuous and 4.5 A peak, and abs max (p3) lists +-6 A peak.
Absolute maximum ratings table (p3) omits VREF and OUT1/OUT2 voltage ratings and lists no minimum junction temperature or ESD HBM rating.
Electrical characteristics (p4) are at TA = 25 C, VM = 24 V; VIL prints typ 0.5 V / max 0.7 V and VIH prints min 1.5 V / max 5.25 V (taken as input levels: 1.5 V least, 0.7 V most).
Input current is IIL = -0.2..0.2 uA (VIN = 0 V) and IIH = typ 33 / max 100 uA (VIN = 3.3 V); input_current uses 100 uA max.
Sleep entry text (p6) says >1 ms while table (p4) gives typ 0.7 ms / max 1.0 ms; wake_time is ~1 ms after INx high for at least 5 us (p6 text only).
No recommended PCB land pattern is printed in the datasheet (land_* items are -).
