Source is TI SBOS741G (Rev. G, April 2020) from mirror static.chipdip.ru; Rev. H exists on ti.com (avoided concurrent hits with other TI readers).
Device marking (p.34-35): INA4180A1IPWR=4180A1, INA4180A2IPWR=4180A2, INA4180A3IPWR=4180A3, INA4180A4IPWR=4180A4; all TSSOP-14 PW, reel 2000.
Abs Max notes (p.7): differential (VIN+)-(VIN-) -26V..26V; input pin current limit 5mA allows exceeding common-mode limits; max IOUT 8mA; storage -65C..150C; ESD CDM +-1000V.
Thermal notes (p.7): RthetaJC(top) 44.3C/W, psiJT 4.7C/W, psiJB 58.6C/W, RthetaJC(bot) N/A (no exposed pad).
Offset/bias (p.8): first line is VIN+=0V (VOS +-25uV typ / +-150uV max, IIB 0.1uA typ); at VIN+=12V VOS is +-100uV typ / +-500uV max, IIB 80uA typ; IIO +-0.05uA typ; nonlinearity +-0.01% typ.
bias_when_off not tabulated (left -); Fig. 21 (p.12, VS=0V) shows IIB rising linearly from ~0uA at VCM=0V to ~102uA at VCM=26V.
PSRR (p.8) is printed in uV/V (+-8 typ, +-40 max), so rejection is - with dB unit per forms.md.
Input resistance RINT (p.24 Table 1): A1=25kohm, A2=10kohm, A3=5kohm, A4=2.5kohm; external filter resistors recommended <=10ohm to limit added gain error.
Package drawing PW 4040064-3/G 02/11 (p.43), land pattern 4211284-2/G 08/15 (p.44); solder mask expansion 0.07mm all around, stencil 14x0.30x1.55mm.
