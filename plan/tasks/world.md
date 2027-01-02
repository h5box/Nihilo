# The world of a robot, and its brain

Branch `claude/nihilo-world`. Since 1 January 2027. You own `python/`, the scene of a machine (`scene` in the source, what stands, falls, slides and is gripped), cameras as a brain sees them, the wire between a machine and a brain outside, the Linux half of
`examples/brain`, and [scene.md](../scene.md), [cameras.md](../cameras.md). Joints, drives, the stop and the rest of the language of machines stay with `arm`, the solver of circuits with `power-physics`, the page with `page`.

The owner wants to build arms and humanoids by AI. Today a machine of ours moves through an empty room. It has to do something in it.

1. **Things that fall, slide and are gripped.** `loose` is decided in `scene.md` and not built. The arm of `examples/arm-driver` or `arm6` takes a cup from the table and puts it on a shelf, in `sim`, with a promise: where the cup stands, that it did not tip, how hard it was held.
   MuJoCo is the referee: the same scene there and here, numbers side by side. Deterministic, as everything.
2. **The eyes**: `expect eye sees cup by 2s` is there. The picture itself goes over the wire to the brain, at the pace and with the delay of the camera that the source names.
3. **A brain outside**: a program in Python, and LeRobot as it is, joined to `nihilo dev` by its wire, by steps or by the clock. First a brain of fifty lines that looks for the cup and lifts it; then one that learned it, trained in MuJoCo or with `nihilo_gym`, and
   judged here with the real firmware and circuits. What a policy does that is late, or stops, belongs to the trial: the machine has to stay safe.
4. **A gait that was learned with the duck's own legs**, faster than 0.1 m/s without falling; ask `arm` first why it leans more here than in MuJoCo.
5. **The Linux half of `examples/brain`**: image, drivers, the program that leads the buses, played in QEMU as far as it goes; what was never on a real module says so.

Speed: a second of `arm6` takes two minutes of a core in full. For a brain the machine is played with joints of a few numbers (`nh_reduced`, docs/ARCHITECTURE.md); the hardest seconds are judged in full afterwards.
