# The body of an arm

Three drives `gear/cycloid-mj5208` turn the base, the shoulder and the elbow; three servos STS3215-C018 nod, turn
aside and roll the wrist. From axis to axis: shoulder 120 mm elbow 120 mm wrist 59.5 mm wrist 60.2 mm disc of the last
servo. The whole weighs 5.9 kg without boards and cables. Nobody has built one yet.

`use link/arm-mj5208` brings these solids and assemblies; `nihilo solids` writes STEP, STL and a sheet that tells the
order of the screws for each.

| Link of the machine | Solid | Assembly, with drive or servo | Its frame |
|---|---|---|---|
| base | `Foot` | `Base` | z up, 0 on the table |
| turret | `Stand` | `Shoulder` | z up, 0 where its boss meets the drive, 125.5 mm above the table |
| upper | `UpperArm` | `Upper` | z along the axis of the shoulder, x to the elbow |
| fore | `Forearm` | `Fore` | z along the axis of the elbow, x to the wrist |
| nod | `WristNod` | `Nod` | z along the axis it nods about, x to the next axis |
| aside | `WristTurn` | `Turn` | z along the axis it turns about, x out of the hand |

A drive counts as part of the link that carries its housing, a servo as part of the link that its case is screwed to.
A grip goes on the disc of the last servo: four M3 on a circle of 14 mm, 60.2 mm from the axis it turns aside about.

## The boards

One board `examples/joint24` goes behind each drive, its parts away from the motor, on spacers of 3 mm with four screws M3 x 8. In
the stand its power plug looks up into the slot, in the foot to the window in the wall, above the two holes for the other cables. The
plugs of the bus have 4 mm between their ends and the wall there, so bend their wires away from the motor. Solder the wires of the
motor before the board is screwed on. They come through the slot beside the middle, if the motor sits in the one of its four places that turns them there.

## In a machine

All of it at 0: the arm stands upright. `nihilo solids` writes it as one STEP file, with the parts to make and to buy and the steps. The numbers are those of the assemblies. Boards, cables and the
`drive` of each joint are yours; a board is a unit `on` its link.

```
use link/arm-mj5208

machine Arm {
    brief "The body of an arm: six axes, two drives of 120 mm links, a wrist of three servos"
    body Arm

    link base { body Base; mass 1759g; centre 0mm -0.1mm 76.6mm; inertia 0.00318kgm2 0.00319kgm2 0.00259kgm2 0kgm2 -2.63e-07kgm2 -9.58e-06kgm2 } // Base
    link turret { body Shoulder; mass 1885g; centre 0.9mm 0mm 67.6mm; inertia 0.00326kgm2 0.00334kgm2 0.0031kgm2 0kgm2 -0.000118kgm2 0kgm2 } // Shoulder
    link upper { body Upper; mass 1844g; centre 112.2mm 0mm -35.8mm; inertia 0.0029kgm2 0.00429kgm2 0.00377kgm2 0kgm2 0.000596kgm2 0kgm2 } // Upper
    link fore { body Fore; mass 213g; centre 41.7mm 0mm 14.8mm; inertia 7.51e-05kgm2 0.00055kgm2 0.000569kgm2 0kgm2 -8.98e-05kgm2 0kgm2 } // Fore
    link nod { body Nod; mass 74g; centre 41.6mm 0.3mm 0.1mm; inertia 1.41e-05kgm2 2.62e-05kgm2 2.65e-05kgm2 4.18e-07kgm2 2.55e-07kgm2 0kgm2 } // Nod
    link aside { body Turn; mass 72g; centre 35.6mm 12.3mm 0.2mm; inertia 2.01e-05kgm2 2.08e-05kgm2 2.62e-05kgm2 -9.62e-07kgm2 2.85e-07kgm2 0kgm2 } // Turn
    link grip { mass 20g; centre 10mm 0mm 0mm; inertia 2e-6kgm2 2e-6kgm2 2e-6kgm2 }  // yours, on the disc of the last servo

    joint turn from base to turret { hinge z; at 0mm 0mm 125.5mm; range -170deg..170deg; torque 8Nm }
    joint shoulder from turret to upper { hinge z; at 47.5mm 0mm 74mm turn y 90deg turn x 180deg; range -100deg..100deg; torque 8Nm }
    joint elbow from upper to fore { hinge z; at 120mm 0mm 1mm; range -100deg..100deg; torque 8Nm }
    joint nod from fore to nod { hinge z; at 120mm 0mm 30.425mm; range -90deg..90deg; torque 3Nm }
    joint aside from nod to aside { hinge z; at 59.5mm 0mm 0mm turn x 90deg; range -80deg..80deg; torque 3Nm }
    joint roll from aside to grip { hinge x; at 60.2mm 0mm 0mm; range -150deg..150deg; torque 3Nm }
}
```

Stretched out level and empty it asks 2.9 Nm of the shoulder and 0.4 Nm of the elbow; with 10 A in its motor, for long,
a drive gives 3.0 Nm, and 6.1 Nm for a short while with 20 A, if its gear loses 22 % as `examples/arm6` takes it.

The drive turns its output the other way round than its motor, 15 to 1: `drive .. ratio -15`, and the firmware has to know it, too.

The ranges are those in which nothing of the arm meets itself; the shoulder passes the side plates of its stand with 1.4 mm of air at 66 to 80 degrees. With the wrist straight or nodding outwards the elbow
bends by 150 degrees to either side. Cables have no way through the axes: they go around outside, and what they allow
is not in these ranges.
