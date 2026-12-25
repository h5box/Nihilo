"""The field at the encoder of the arm: magnet 0.5 mm inside the outer face of BackPlate (machine.step), board on spacers of the README, die of the AS5047P 0.694 mm above the board (datasheet, figure 44)."""
import sys, io, contextlib, numpy as np; sys.path.insert(0,"mine")
with contextlib.redirect_stdout(io.StringIO()): from magnet_z import bz
for spacer in (3.0,2.5,2.0,1.5):
    g=spacer+.5-.694
    print(f"spacers {spacer} mm: {g:.2f} mm to the die:", ", ".join(f"{n} {bz(g*1e-3,br=b)*1e3:.1f}" for n,b in (("N35",1.17),("N42",1.28),("N52",1.43))), "mT; at -+0.15 mm N35", round(bz((g-.15)*1e-3)*1e3,1), round(bz((g+.15)*1e-3)*1e3,1))
lo=[g for g in np.arange(.3,4,.01) if bz(g*1e-3)>=35e-3]; print("35 mT with N35 up to", round(max(lo),2), "mm from the die,", round(max(lo)-.306,2), "mm above the package")
lo=[g for g in np.arange(.3,4,.01) if bz(g*1e-3,br=1.43)>=35e-3]; print("35 mT with N52 up to", round(max(lo),2), "mm from the die,", round(max(lo)-.306,2), "mm above the package")
print("board at z = 20 as machine.md says: die at 22.29, magnet at 34.5:", round(bz(12.2e-3)*1e3,2), "mT")
