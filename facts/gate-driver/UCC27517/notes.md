Single-channel low-side driver with both noninverting (IN+) and inverting (IN-) inputs; control left - since it is one output driven by two selectable inputs (inverted=none for IN+ drive).
Figure 20 block diagram (p13) shows 230 kohm pull-down on IN+ and 200 kohm pull-up to VDD on IN-, holding OUT low when inputs float; p4 mistakenly tells UCC27517 users to "connect pin 2 and pin 3" (copy-paste from UCC27516 where pins 2-3 are GND).
p5 abs max lists IOUT_DC 0.3 A and IOUT_pulsed (0.5 us) 4 A; OUT allows -2 V pulses under 200 ns; IN+ and IN- are not restricted by VDD (max 20 V abs max, 18 V operating).
p1 features claim "9-ns" typical rise time while p7 Switching Characteristics prints 8 ns typ / 12 ns max at VDD=12 V, CL=1.8 nF (used p7).
p6 EC omits normal quiescent IDD (only graphs on p9) and lists startup current IDD(off) at VDD=3.4 V (40/100/160 uA when IN+=VDD, IN-=GND); ROH/ROL used at VDD=12 V (highest supply printed; p16 notes ROH measures only the P-channel portion of the hybrid pullup).
p6 UVLO VON 25 C row is 3.91/4.20/4.5 V vs full-temp 3.70/4.20/4.65 V (used); p5 notes RthetaJC(bot) n/a for SOT-23-5.
In values.csv, pin=IN- is written IN-* and pin=IN+/IN- as IN-/IN+ because facts.py strips trailing '-' characters when validating pin conditions.
