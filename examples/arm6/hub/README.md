# The hub of the arm with six joints

Three brushless joints on CAN FD (base, shoulder, elbow) and three bus servos STS3215 (the wrist) as
one arm, for a computer that writes lines of text.

**So far this is only its firmware**, `fw/hub.c` and `fw/hub.h`, which knows no pins and no clock.
`cargo test -p nihilo-native --test hub` runs it against the firmware of three joints with simulated
motors and three simulated servos. What is missing: the board, the program that connects the hub to
the peripherals of its chip, a project that `nihilo` can check, and a run with the bodies of the arm.

## Who is who

| Joint | What | Address | Range | Fastest on the way |
|---|---|---|---|---|
| 1 base | brushless joint, docs/JOINT.md | CAN node 1 | ±170° | 2 rad/s |
| 2 shoulder | the same | CAN node 2 | ±100° | 2 rad/s |
| 3 elbow | the same | CAN node 3 | ±150° | 2 rad/s |
| 4 wrist | STS3215, 12 V | servo 4 | ±100° | 1.2 rad/s |
| 5 wrist | the same | servo 5 | ±100° | 1.2 rad/s |
| 6 wrist | the same | servo 6 | ±170° | 1.2 rad/s |

A servo stands at 0° at step 2048. The ranges are those of the table `ARM` in `fw/hub.c`; the links
have to allow them.

## On the buses

500 times a second each joint on CAN gets a command, `0x100` + node, and answers with `0x180` + node.
Every 10 ms the servos are told their goals in one packet, and asked in another one 2 ms later. Who
has not answered for 34 ms is lost. A stop is one frame with identifier `0x000` to all joints. The frames stand in docs/JOINT.md.

The servos get a third of their torque (register 48: 330), an estimate of what keeps three blocked
ones at about 1 A each, for a 12 V supply of 3 A.

## Starting and stopping

1. Power on, stop released: everything is off. The joints on CAN do not know their place after
   power-up; `here A B C` tells it to them, in degrees.
2. `start` holds the arm where it is. It is refused, with the joint and the reason, as long as one is
   silent, out of its range, has a fault or does not know its place.
3. `go A B C D E F` moves all six so that they arrive together; `there` follows.
4. The emergency stop cuts 24 V and 12 V without the hub: that is up to the board. The hub sees the
   line, sends the stop once and says `stopped: the stop is pressed`. **Without power the arm falls.**
5. If a joint falls silent, is held or reports a fault, the others come to rest and are held, and
   `stopped: ...` says which one it was.
6. After any stop only `clear`, then `start`, move it again; releasing the button does not.

`fw/hub.h` lists all lines.

## What the board has to do

Call `hub_tick()` 500 times a second with the state of the stop line, hand over each frame, byte and
character, and send what `board_frame()`, `board_servos()` and `board_say()` give it.
