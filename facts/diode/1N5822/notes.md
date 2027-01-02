T_A max in Maximum Ratings (p. 2) is 80 C for 1N5822 at rated V_R(dc), P_F(AV)=0, R_thetaJA=28 C/W (thermal runaway limit, Note 3 p. 4); no general operating ambient range is printed.
theta-ja (28 C/W max, p. 2) requires Mounting Method 3 (2.5" x 2.5" copper surface, L=1/2"); Note 5 (p. 6) gives 50-55 C/W typical on a small-copper PCB (Method 1) depending on lead length.
amps (3.0 A) at T_L=95 C assumes V_R(equiv)<=0.2*V_R(dc) and R_thetaJA=28 C/W; lead temperature is referenced on the cathode lead 1/32" from the case (Note 1, p. 2).
surge_time 8.3 ms is taken from "half wave, single phase 60 Hz" for one cycle (p. 2, Fig. 8 p. 7), at T_L=75 C under rated load conditions.
forward_curve omits 0.03 A (1/100 of 3.0 A) because Fig. 7 (p. 7) begins at 0.05 A; Fig. 7 plots a single 25 C curve shared across 1N5820-1N5822.
capacitance is - because junction capacitance appears only in Fig. 10 (p. 7), not in any table.
theta_jl (10 typ, 16 max C/W) is R_thetaJ (junction-to-case per anode/cathode side) from Note 4's two-branch thermal model (p. 6); Fig. 4 (p. 5) plots both-leads R_thetaJL vs lead length as a curve.
Unformed axial lead length K=25.40 mm min (Case 267-05, p. 8) is omitted from lead_length and leads_down; no recommended PCB footprint is given.
