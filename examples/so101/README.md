# SO-101

The arm SO-101 of The Robot Studio on a table, with the board of [arm-driver](../arm-driver/README.md) behind it, a camera above it, a tray and two blocks. The board
runs its real firmware, the six servos speak their own protocol, and LeRobot talks to them through a serial port as to a real arm: it does not know that there is none.

    nihilo check                                                    # right after each change
    nihilo dev --ports                                              # the arm, its page, and its serial port, build/live/driver/pc
    PYTHONPATH=../../python python3 eyes.py                         # beside it: switches the supply on and passes the pictures of the camera on
    python3 take.py build/live/driver/pc                            # beside both: LeRobot takes the blue block to the tray

`eyes.py` and `take.py` need what `tools/lerobot.txt` names. LeRobot finds servos that have forgotten their calibration, as every new simulation has, and asks whether to use its
file: Enter. The file is `calibration/simulated.json`: with it every joint is at 0 where the model of the arm has its 0, half way between its stops.

`take.py` is told where the camera hangs, how large a block is and where the tray stands, and nothing else. `SO101Follower` and `ZMQCamera` are LeRobot's own, untouched; `eyes.py` speaks
as LeRobot's image server does. Other programs of LeRobot find the arm the same way:

    lerobot-teleoperate --robot.type=so101_follower --robot.port=build/live/driver/pc --robot.id=simulated --robot.calibration_dir=calibration ..

## What has been seen

On a computer with four processors and nothing else to do, on 1 January 2027: LeRobot connected, looked, took the block and stood it into the tray, each time in some 30 s: five times of five with the
block where the source puts it, 4 mm beside the middle of the tray (`cargo test -p nihilo --test so101` with `NIHILO_LEROBOT` repeats one), and at five other places, once each:

| Block, mm | Turned by | Seen at | Turned by | In the tray, beside its middle |
|---|---|---|---|---|
| 230, 20 | 30 degrees | 230, 20 | 29 degrees | 2 mm |
| 280, 90 | 10 degrees | 280, 88 | 9 degrees | 5 mm |
| 240, 90 | 80 degrees | 240, 88 | 81 degrees | 5 mm |
| 290, -40 | 0 | 289, -40 | 0 | 2 mm |
| 220, 50 | 60 degrees | 221, 49 | 61 degrees | 4 mm |

That is ten runs and no rate of success. At 300, 0 mm the hand cannot point straight down above the block any more, and the program says so and stops. Another light, a block that is hidden in part, and places
near the other block have not been tried. With a compiler running beside it LeRobot lost servos or pictures and gave up, as the next section says.

## What to know

- **Do not squeeze.** The first `take.py` sent the jaw 14 degrees further than the block lets it. LeRobot sets the servo of the gripper to report too much current from 1.6 A for 2 s, and the board made it
  weaker only above 2.0 A: in some of the runs it saw that report, held the arm still over the tray, ignored what LeRobot wrote, and took the supply away some seconds later. LeRobot noticed at the very
  end, when no servo answered. The board now makes the gripper weaker after a second above 1.5 A; a test shows that with the settings of LeRobot, these runs have not been played again. The jaw goes some
  3 degrees too far since then. Register 17 of number 200 on the bus says why the board stopped (`../arm-driver/fw/guard.h`).

- **Everything goes by the clock here**, for LeRobot does. A computer that simulates the arm at half its pace lets LeRobot wait twice as long for each answer, and it gives up after 50 ms; a picture older than 1 s it refuses as well. Close what
  else is running. The page tells the pace.
- **A joint rests beside its goal**, up to 2 degrees, where the weight of the arm and friction hold it: LeRobot sets the servos softly and without an integral part. `take.py` reads where they are and pushes
  on before it closes the fingers and before it opens them. Without that the block once hit the wall of the tray and twice fell on its side.
- **The numbers of the arm** are those of the MuJoCo Menagerie: weights, joints and the small shapes on the fingers, and no link stands 5 µm beside that model in any pose
  (`cargo test -p nihilo-motion --test so101`). Centres and moments of the links are told apart from the parts drawn here (J018), by up to 4 mm: they are filled evenly, real ones are not.
- **The elbow** folds to 85 degrees, not to 97 as in that model: with the upper arm upright the hand is at the shoulder by then. Its makers let a person find the stops; so does `lerobot-calibrate`.
- **The fingers** touch with three balls each, as in that model. Friction, 0.5, and the 60 ms of a picture are estimates.
- **The board sits behind the base** at a place that nobody has made a holder for, and no cable is drawn.
- Before you run it at a real arm read the README of the board, above all what the emergency stop does.
