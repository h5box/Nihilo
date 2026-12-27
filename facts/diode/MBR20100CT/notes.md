Document: onsemi MBR20100CT/D Rev. 1 (January 2015, 4 pp.); package drawing is separate doc 98ASB42148B Issue AL (05 Feb 2025, CASE 221A TO-220-3, 1 p., cited as B1).
Other orderable numbers on p.2: MBR2080CTG (volts=80V) and MBR2090CTG (volts=90V); all three are TO-220-3, 50 Units / Rail (tube 50).
Dual common-cathode Schottky: p.1 headline says 20 A Total (10 A Per Diode Leg), while p.2 Maximum Ratings, Electrical Characteristics, and p.3 curves are all per diode leg (IF(AV)=10 A at TC=133C, IFRM=20 A, IFSM=150 A).
surge_time=8.3 ms corresponds to halfwave single-phase 60 Hz printed on p.2; amps_temperature=133C is TC (case).
source.csv ambient is - because p.2 prints operating junction temperature TJ=-65C..175C (not ambient). No watts (at 25C ambient), capacitance, recovery, or esd-hbm rating is printed.
forward_curve (Fig.1, p.3, TJ=25C): 1 A -> 0.465 V, 10 A -> 0.724 V; one hundredth of amps (0.1 A) is below the plotted axis (0.4 A bottom).
reverse_curve (Fig.2, p.3, VR=20 V = 1/5 of 100 V): 25C -> 0.00014 mA, 100C -> 0.24 mA. Table reverse (p.2) gives max iR at TC=25C (0.1 mA) and TC=125C (6.0 mA).
pins.csv: pad 4 is the TO-220 metal tab, explicitly numbered 4 and tied to cathode 2 on p.1 and 221a.pdf Style 6 (4,K,passive).
case.csv (B1, TO-220-3): vertical orientation (body_along=D, body_across=A, height=E, leads_down=L, lead_width=b1); extra dims: c=0.36..0.61 mm, b=1.15..1.52 mm, A1=1.15..1.41 mm, H1=5.97..6.47 mm, hole P=3.60..4.09 mm, D1=8.43..8.83 mm, E1=12.58..12.98 mm.
