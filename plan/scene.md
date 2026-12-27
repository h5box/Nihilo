# How a source says what a robot touches

What stands still is built (27 December): `scene { friction 0.6; link table { .. } }`, [LANGUAGE.md](../docs/LANGUAGE.md), and `expect eye sees cup by 2s`. What falls, slides or can be
gripped is for January, together with power-physics. Tables, cups and steps belong into the source, for the simulation has to know them ([view.md](view.md)). They belong to no machine: they are not bought, not
weighed and not in `machine.step`.

One new statement in a machine, `scene`. In it stand `link`s with the words of a link, and one word that a link has not: `loose`.

```
machine Arm6 {
    ..
    scene {
        link table { box 600mm x 400mm x 20mm; at 300mm 0mm 190mm }                                    // nothing moves it
        link step  { box 300mm x 600mm x 150mm; at 900mm 0mm 75mm }
        link cup   { cylinder 70mm x 95mm; mass 120g; loose at 250mm 100mm 247.5mm; friction 0.4 }     // it falls, slides and can be gripped
    }
    link finger { ..; pad 3mm at 0mm 12mm 40mm }                                                       // as today: what of the machine touches
}

scenario fetches for 6s {
    place cup at 260mm -80mm 247.5mm                 // otherwise it stands where the scene has it
    expect touch finger cup by 2s
    expect height cup 300mm.. from 4s to 6s
    expect hub/eye sees cup by 2s                    // cameras.md
}
```

**What is there already.** `rt/nh_bodies.c` has blocks, boxes on a link or in the world, and pads, balls that touch them with a spring and dry friction. A table and a step are blocks. So the first half is words, a
check, and drawing: nothing new is computed.

**What is new**

- A cup is a second tree of bodies: `nh_bodies` moves one tree, with one base. It needs several, each with its own six directions, and forces between them. They meet only by pads, so that each tree is
  solved for itself, as today, and the pads carry over what acts between them.
- A cylinder that pads touch. The cup itself needs pads around its foot to stand on something: eight on the edge, made by the program and shown by `check`, since a ring of points tips over a little sooner than a
  circle: with eight at 1 - cos 22.5 degrees, 8 % less of its radius in the worst direction.
- `place`, `expect touch A B` and `expect height THING`, `sees`. `things` gets each of them as a `link` of no unit, which one can push.

**`check`.** A thing in the machine or in another at the beginning; one that is `loose` over nothing; `loose` without `mass`; a machine that cannot touch it, for it has no pad (a warning, for else one
wonders why the hand goes through); a joint whose range goes through a table is told by `nihilo motion` as today.

**What is compared.** A cup that slides down a slope of known friction, and one that tips when it is pushed above its middle: both have a formula. A cup between two fingers that is lifted, against MuJoCo with the same pads.

**What nobody claims.** Pads are points: a face on a face, a cloth, something soft, a cup with water and a handle through which a finger goes are left out. Friction is one number for a pair, the lesser of the
two. Whether a real hand holds a real cup is not told by that, and the page says so.

**Decided**

1. It stands in the machine, one `scene` without a name. The day a machine needs several, `scene kitchen` comes on top.
2. A judge in seconds (B012) plays a joint alone, and what the cup does to it is in the load at its shaft. That stays as it is.
3. Order: what stands still and `sees` first, without a change of `nh_bodies.c`; the cup after that.

**Open for the cup.** A pad has one friction today, whatever it touches. A cup with its own needs the lesser of two for each pair, in `nh_bodies.c`. A pad goes through a cylinder until then (J045).
