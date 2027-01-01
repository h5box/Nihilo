# Rods: closed chains of links

For the ankle of a humanoid, which two rods move by two motors in the shank, and for an elbow whose motor sits at the shoulder. Steps 1 to 6 are done on 1 January 2027
and in docs/LANGUAGE.md, but for what the end of this page names.

```
joint crank_l from shank to crank_l { hinge y; at ..; range -60deg..60deg; drive s/left.SHAFT ratio -15; safe damp; speed ..; torque .. }
joint crank_r from shank to crank_r { .. }
joint pitch   from shank to cross   { hinge y; at 0mm 0mm 0mm; range -50deg..30deg }    // no `drive`: the rods move it
joint roll    from cross to foot    { hinge x; at 0mm 0mm 0mm; range -20deg..20deg }

rod left  from crank_l at 40mm 0mm 0mm to foot at -40mm  30mm 10mm { round 5mm; material steel; force 1.5kN }
rod right from crank_r at 40mm 0mm 0mm to foot at -40mm -30mm 10mm { round 5mm; material steel; force 1.5kN }
```

- **One new word.** A rod has a ball at each end, in the frame of each link. It turns about its own length as it likes, and nobody asks how it does.
- **Its length is not written**: it is the distance of the two places when all joints are at 0. So no number can contradict another, and the joints still form a tree.
- `round` and `material` say how much it gives and weighs; half of its weight counts at each end. `mass 12g` instead of what they give, with the ball ends. `force` is what it bears, ends and all.
- **Poses.** `pose crank_l 20deg` in a scenario puts the joints that have a `pose` there, and those without one follow. If nobody can follow, that is an error that says by how
  much which rod is too short.
- **Left out at first:** play in the ball ends, the angle at which a ball end hits its fork, and a rod that hits something. A pin in place of a ball (a four-bar of plates) is three such
  rows instead of one and could be another word later; a rod between two parallel hinges does the same already.

## How it is computed

The engine solves each step at its end, with one row for each thing that pushes. A rod is such a row: a spring of E A / L between two points, in both directions, as stiff as it is. The
tree stays a tree, so nothing else in the engine changes. Outside of the engine (poses, the torque against the weight, film) the joints that follow are found by Newton from the last pose.

Belts that run over a joint are in docs/LANGUAGE.md as `over`: the spring of an elastic gear between shaft, joint and the joints on its way.

## Steps, each with its test before it

1. Engine: a row for each rod. Against MuJoCo (a spatial tendon of one length), a four-bar against its formula, energy, a rod as spring against E A / L.
2. Language, `ir`, mass, `diff`. Errors: both ends on one link, both ends at one place, a rod that no joint could move.
3. Poses: whoever asks for the pose of a machine gets a closed one: `sim`, film, `solids`, camera.
4. `check`: the torque against the weight through the rods; a range that a rod does not let the joints reach; the most a rod bears, and when it buckles (Euler).
5. MJCF (tendon and equality); URDF cannot say it and the command says so.
6. An ankle as an example: two motors, two rods, pitch and roll held and moved by the firmware that is there.

The most that a rod bears in a scenario, `expect rod`, and rods in the film and in `solids` followed on the same day.

Left: rods in the list of parts; `watch` and `sim --quick`; an ankle drawn for a printer.
