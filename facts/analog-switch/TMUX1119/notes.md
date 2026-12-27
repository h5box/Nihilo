Rev C sets Abs Max IS/ID(CONT) to IDC +/- 10% referring to Sec 5.3 rather than a fixed number; Sec 5.3 lists IDC in NOM only (150 at Tj=25C [unit cell blank], 120 mA at 85C, 60 mA at 125C, 50 mA at 130C), so amps is -.
Sec 5.1 footnote (5) misprints DGS(SOT-23) for the DBV package; DCK is unaffected (Ptot 300 mW derates above TA=77C by 4.11 mW/C).
No separate tON/tOFF is specified because TMUX1119 is a 2:1 SPDT switch with SEL only; Sec 5.5 gives tTRAN 12 ns typ / 19 ns max at VDD=5V (-40C..125C, p5).
IS(OFF) explicitly specifies VDD=5V (typ +/-0.005 nA, max +/-0.9 nA over -40C..125C); Sec 5.6 RON FLAT prints 1.9/2/2.2 ohm in TYP (unused since 5V is highest supply).
RthetaJC(bot) is N/A on p4 (RthetaJC(top)=206.0 C/W, RthetaJB=128.3 C/W, psiJB=128.0 C/W); SEL is fail-safe to 5.5 V regardless of VDD (p18).
DCK0006A land pattern dimensions are reference values in parentheses (p31); TMUX1119DCKR.A/DCKRG4/DCKRG4.A omitted per plating rule and DBVR* omitted as different package.
