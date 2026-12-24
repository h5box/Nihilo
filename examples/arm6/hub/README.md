# The hub of the arm with six joints

**Never on a battery without a fuse of its own.** Nothing on the hub limits the current when its switch closes into a short
of the cable to the joints, and it closes by itself at power-up and when the button is let go. The transistor may die with
a short then, and from that moment on the button no longer cuts the 24 V, and nobody notices.

Three brushless joints on CAN FD (base, shoulder, elbow) and three bus servos STS3215 (the wrist) as
one arm, for a computer that writes lines of text.

`fw/hub.c` is the arm: it knows no pins and no clock. `fw/main.c` ties it to the chip, and `hw/main.nhl` is the board.

    nihilo -C examples/arm6/hub check
    nihilo -C examples/arm6/hub sim

The first simulation takes some minutes. The joints in it are played: `packages/hub-bench` has one that speaks as a real
one does and turns a wheel. `cargo test -p nihilo-native --test hub` runs `hub.c` against the firmware of three joints
with simulated motors.

**What is missing:** the board has never been routed or built, and `redteam` has not attacked it. A run with the bodies of the arm is the matter of
`examples/arm6` as a whole.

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

## The board

| Plug | What | Contacts |
|---|---|---|
| `supply` | XT30, 24 V in | + and - |
| `joints` | XT30, 24 V out for the three joints | + and - |
| `bus` | JST GH, to the first joint | CANH, CANL, stop, ground |
| `stop` | JST XH, the button `estop` | its contact that opens |
| `j4`, `j5`, `j6` | Molex SPOX, one servo each | signal, 12 V, ground |
| `usb` | USB-C, text; no power is taken from it | |

An STM32G474: its smaller sister has a single CAN, on the pins of its USB. The hub is one end of the CAN bus, with its
resistor on the board; the last joint is the other.

The button carries the line of the stop, 3 V while it is closed. Open, or with its cable off, the line falls, and three
things follow without the controller: each joint takes the gates of its motor away, the switch at the input takes 24 V
from the joints, and with that 12 V go away from the servos, whose converter hangs behind the same switch. The firmware
cannot hold the switch closed, it can only open it: 24 V need the line and a program that runs. The hub keeps its own
supply and says what happened.

**What still goes wrong.** If the switch transistor fails shorted, the button no longer takes 24 V away; the fuse melts
only when more than its 15 A flow. The joints still let go by the line, but the servos keep their 12 V, and the hub can
do no more than tell them to go loose. Two wires of the stop's cable that touch each other stop nothing at all. This is a
stop for a small arm on a table, not a safety function of any standard.
