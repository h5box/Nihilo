Table 6.5 (p6) sub-header lists REF33xx (REF3312, REF3320, REF3325, REF3330, REF3333, REF3340) — omits REF3318 and names REF3340, which has no rows in Table 6.5 or the addendum.
Package Option Addendum (p23-25) prints `null (null)` for Package | Pins on non-.A orderables (including REF3330AIDBZR and REF3333AIDBZR); the matching .A plating rows show `SOT-23 (DBZ) | 3`.
source.csv lists all SOT-23-3 (DBZ) orderables across REF3312..REF3333 (listed parts REF3330AIDBZR, REF3333AIDBZR first), omitting .A/G4/1G4 plating variants and DCK/RSE packages.
Table 6.3 (p5) VIN min is VOUT + 0.2 V (1.7 V for REF3312); omitted from operating low because it depends on VOUT.
Table 6.1 (p5) lists abs max output short-circuit current ISC = 180 mA; Table 6.5 (p6) typical ISC (sourcing and sinking) is 35 mA (entered in values.csv short_current).
Table 6.5 (p7) gives Specified range -40C..125C (entered in limits.csv ambient, matches addendum) and Operating range -50C..150C (same as Table 6.1).
drift (p6) is 9 typ / 30 max ppm/C (-40C..85C, entered) and 8 typ / 30 max ppm/C (-40C..125C). dropout at ILOAD=±5mA (p6) is 110 mV typ / 160 mV max at 25C; typ rises to 120 (0..70C), 135 (-40..85C), 180 (-40..125C).
quiescent_current (p7) is 3.9 typ / 5 max uA at 25C, 4.4 / 6.5 uA (-40..85C), and 4.8 / 8.5 uA (-40..125C); values.csv takes 3.9 (25C typ) and 8.5 (widest-temp max).
