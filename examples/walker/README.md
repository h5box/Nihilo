# A machine that walks

A biped of ten bus servos (STS3215, 12 V). MuJoCo moves the bodies and knows the ground; `nihilo step` moves everything that is in the
joints: the servos with their gears, the bus, the board of `examples/arm-driver` with its firmware, USB and the supply. The two meet
every millisecond (`python/nihilo_gym/limbs.py`, `registry/world/limbs`).

The question: does a gait that walks on the ideal joints of a simulator still walk on real electronics?

    export PYTHONPATH=python                      # needs mujoco, numpy and gymnasium
    python examples/walker/walk.py ideal          # MuJoCo alone, with the actuators that its Menagerie has for this servo
    python examples/walker/walk.py whole          # the same gait on servos, bus, board and supply
    python examples/walker/walk.py whole --gain 32 --load 2 --volts 10.5
    python examples/walker/compare.py --at-once 4 # the second table below, about ten minutes

The robot is our own and has never been built. It weighs 1.1 kg: the servos 55 g each from their datasheet, the
rest estimated. `--joints 12` can turn the legs about the upright, `--joints 14` has a head. **On the servos only the ten walk today:** the
board of `examples/arm-driver` is drawn for eight. It pulls their line down through 540 ohm, against a pull-up in each servo (45 kohm, an
estimate): to 0.43 V with ten of them and to 0.55 V with fourteen, and a servo takes no more than 0.45 V for low. With twelve or fourteen none hears a
word, and the robot stands still. With 200 ohm in its place they walked 0.43 and 0.40 m in 8 s, but then the board no longer bears
12 V on that line. The gait is a plain one:
the body swings from foot to foot like an inverted pendulum, 0.4 s and 30 mm for each step, 50 orders a second. It measures nothing, unless
`--balance` lets the ankles turn the body back upright, as with a gyroscope.

## What comes out

With soles 60 mm wide it walks on both:

| | ideal joints | servos, P = 16 | servos, P = 32 |
|---|---|---|---|
| way in 7 s, of 0.50 m wanted | 0.45 m | 0.42 m | 0.27 m |
| hips and ankles behind their orders | 6 to 7 ms | 94 to 102 ms | 58 to 70 ms |
| knees | 13 ms | 124 ms | 95 ms |
| what is left if one allows for that | 0.3 to 0.8° | 0.9 to 2.3° | 0.3 to 1.7° |
| supply | | 0.56 A, 0.81 A at most | 0.64 A, 1.11 A at most |
| voltage at the servos, 12 V at the plug | | 11.95 V at least | 11.94 V at least |
| lost answers of 4000 | | 0 | 0 |

P is register 21 of the servo; LeRobot writes 16.

With 2 kg on top and soles 30 mm wide it is on the edge. Eight walks of 8 s with steps of 24 to 38 mm; how many did not end in
a fall:

| | ideal joints | servos, P = 16 | servos, P = 32 |
|---|---|---|---|
| no balance | 0 | 8 | 8 |
| balance 0.5, 0.05 s | 4 | 8 | 8 |
| balance 1, 0.05 s | 3 | 6 | 8 |

- **The servos are late, and that is nearly all there is.** A tenth of a second at P = 16: they are soft springs behind a
  motor that brakes itself. Bus, board and supply add nothing that one sees in the gait.
- **Here the ideal joints are the worse ones.** They are 55 times as stiff, and a stiff leg tips over the edge of its sole where a soft one gives way.
  Who tests only on them would reject a gait that works on the servos.
- **Balance is not needed on the servos, and too much of it hurts.** Without it all sixteen walks end upright. With the stronger feedback, 1, two of
  eight fall at P = 16, where the ankles follow late.
- **P = 32 instead of 16 makes it stand more firmly, not walk further.** It shortens the lateness by a third for a seventh more current, and none of its
  24 walks falls. But it comes 0.27 m far instead of 0.42 m on the wide soles, and 43 to 71 % of the way instead of 64 to 80 % on the narrow ones. With
  2 kg on wide soles it is the other way round: 3.1 m in a minute instead of 2.8 m.
- **Heat and supply are no limit.** After 60 s with 2 kg on top (soles of 60 mm, balance 0.5) the warmest servo says 26 °C at 25 °C around it; it takes 0.80 A at
  P = 16 and 0.89 A at P = 32, and 1.5 A at most.

Eight walks are few: 3 and 4 of 8 are the same number, and so are 6 and 8; 0 and 8 are not. All of this was computed on 25 December 2026, with the
friction that others have measured on this servo.

## How fast

Eight seconds of walking, alone on a shared server with four cores, asking all joints for their angles 50 times a second:

| joints | times real time |
|---|---|
| 10 | 0.34 |
| 12 | 0.30 |
| 14 | 0.29 |

The lines for 12 and 14 joints are older than the 540 ohm. A minute of walking took 150 s with two walks at once. The simulation itself takes one core.

## What it leaves out

Nobody has measured a real robot against this. The supply is 12 V behind 0.05 ohm, not a battery that runs empty. The plugs of the board are
drawn for eight servos: more hang in chains, whose wires have no resistance here. The legs pass through each other. The gyroscope
is perfect. The robot falls when its body is below 60 % of its height. How servos and joints
exchange their forces is right to a millisecond: an arm moved this way and one moved by our own engine differ by
0.02° on the average, and by 0.5° for a moment when it leaves its stops (`crates/nihilo/tests/walker.rs`).
