# From the box of servos to the first step

中文：[README.zh.md](README.zh.md)

The [steps with pictures](../inside/README.md#in-which-order) say how the duck is put together. This page says what comes before them and what comes after.

**Nobody has done this yet.** No real servo, no real board and no real Raspberry Pi has been in a hand. All of it was tried in the computer. If something is not as it is written here: stop, pull out
the supply, and say what you saw.

In this order:

| | what | when |
|---|---|---|
| 1 | [each servo gets its number and its middle](#1-numbers-and-middles) | before the steps with pictures |
| 2 | [the card of the small computer](#2-the-card) | before the steps with pictures: later no hand gets at it |
| | the steps with pictures | |
| 3 | [are all fourteen there?](#3-are-all-fourteen-there) | when the duck is together |
| 4 | [every joint alone](#4-every-joint-alone) | |
| 5 | [the legs are put right](#5-the-legs-are-put-right) | |
| 6 | [LEVEL](#6-level) | after 5, not before |
| 7 | [walking](#7-walking) | |

The programs say on the screen what to do. With `--zh` they speak Chinese. They ask before they change or move anything, and joints turn slowly and with a part of their force only, until the duck walks.

## 1. Numbers and middles

New servos all have the number 1. The duck wants 1 to 14. And each servo has to know where its middle is. Built in, they can no longer be told apart. So this comes first. Count on an hour for all of them.

**On the table:** a computer with Python 3.9 or newer; the USB adapter for the servos; a USB-C cable that carries data; the charger of the duck, 12.6 V; the servos with what lies in their boxes; a small
Phillips screwdriver; two screws M3x12; a ruler; a pen.

**Once:**

1. On the computer: `pip install pyserial` (on a Mac: `pip3`, and `python3` instead of `python`)
2. On the adapter: put both yellow jumpers on **B**.
3. Plug the charger into the adapter. The lamp PWR burns. Use no other supply: it has to be 12.6 V at most, with plus inside the plug, as the adapter's [circuit diagram](https://files.waveshare.com/wiki/Bus-Servo-Adapter-(A)/Bus%20Servo%20Adapter%20(A)-Sch.pdf) wants it. Nothing protects
   the adapter and the servo from a plug that has it the other way round: measure once.
4. USB cable from the adapter to the computer.

**Then for each servo, 1 to 14:**

1. Plug in this one servo with the cable from its box, no other.
2. In this directory: `python servos.py number 1`. For the next one `number 2`, and so on.
3. It says what it has found and asks. Answer `y`.
4. The shaft turns slowly to its middle and stays there. Now the disc goes on, the one **with teeth in its hole**, onto the shaft with teeth. Its four holes shall stand like a **+** on the case. Hold the
   disc with your fingers while you tighten the screw in its middle.
5. Turn the two M3 screws a little way into two holes that face each other. Lay the ruler against both. It has to run along the case. If it does not, type by how many degrees the disc has to turn: `2`
   is the way a clock's hands go, `-2` the other way. As often as you like. When it is straight: only Enter.
6. Write the number on the case, **on the side of this disc**. The other disc goes on the other side; it turns freely.
7. Numbers 3, 4, 5, 8, 9 and 10 now turn on a little by themselves, to where the pictures show them. Leave them like that.
8. "Number 1 is done." Pull its plug.

It went well when each servo has its number on it and the program has said that it is done. Without a supply the servo forgets nothing.

**Which number goes where.** Left is always the left of the duck. The last column says where the side with the number looks when the servo is in its place. If it looks the other way, the joint turns the wrong way.

| number | joint | where you find it in the steps | the side with the number looks |
|---|---|---|---|
| 1 | left hip, turns the leg | The whole duck, where it says servo 1 | down |
| 2 | left hip, swings it sideways | The whole duck, servo 2 | ahead |
| 3 | left hip, swings it ahead and back | Left leg, servo 3 | left, outward |
| 4 | left knee | Left thigh, knee servo | left, outward |
| 5 | left ankle | Left shank, ankle servo | left, outward |
| 6 | right hip, turns the leg | The whole duck, where it says servo 6 | down |
| 7 | right hip, swings it sideways | The whole duck, servo 7 | ahead |
| 8 | right hip, swings it ahead and back | Right leg, servo 8 | right, outward |
| 9 | right knee | Right thigh, knee servo | left, inward |
| 10 | right ankle | Right shank, ankle servo | left, inward |
| 11 | neck | The whole duck, where it says servo 11 | left |
| 12 | nod | Neck, where it says servo 12 | left |
| 13 | turns the head | Frame of the head, where it says servo 13 | up |
| 14 | tilts the head | Frame of the head, where it says 14 | back |

**When you screw a part onto its disc:** do not turn the disc to make it fit. It stands as in the picture already. Put in all four screws loosely, turn the part to the middle of its play, then tighten them crosswise.

| if | then |
|---|---|
| "No servo answers" | Does the lamp PWR burn? Jumpers on B? Both plugs of the cable pushed in? |
| "more than one servo on the cable" | Leave only one plugged in |
| "the wrong kind of servo" | It is the one for 7.4 V. Pull it out at once. The right one is the STS3215-C018 |
| "Something blocks the joint" | Take away what is in its way. Begin again |
| somebody has turned a disc, or taken it off | `python servos.py middle 4` with the number of that servo |
| it has got the wrong number | `python servos.py number ..` once more, with the right one |
| it turns the other way than the program says | Stop. Say so. Then our programs would be wrong for all fourteen |

## 2. The card

The small computer in the duck starts from a memory card. It goes in while the board is put onto its gate, and later no hand gets there. So make it now, and try it on the table.

1. On your computer: the program **Raspberry Pi Imager** from raspberrypi.com. Device: Raspberry Pi Zero 2 W. System: **Raspberry Pi OS Lite (64-bit)**. Then the card.
2. It asks for settings. Name: `duck`. A user and a password: write them down. The name and the password of your WLAN; it has to be one with 2.4 GHz. SSH: on, with password.
3. Has the board been tried as [its own page](../../../examples/duck/board/HANDOVER.en.md) says? Then: card into the small computer, small computer onto the board, the way round that this page says. **The wrong way
   round destroys it.** Battery in, press the button. The first start takes some minutes.
4. On your computer, in the directory of this project, with your user instead of `USER`:

       scp plan/duck/first/duck.py plan/duck/first/servos.py plan/duck/walk/program.py plan/duck/walk/BEST_WALK_ONNX.onnx examples/duck/board/pi/duck_senses.py USER@duck.local:
       scp examples/duck/board/pi/config.txt USER@duck.local:duck-config.txt
       ssh USER@duck.local

5. Now you are on the small computer. Type:

       sudo apt update
       sudo apt install -y python3-numpy python3-serial python3-spidev
       (echo; echo "[all]"; cat duck-config.txt) | sudo tee -a /boot/firmware/config.txt
       sudo sed -i 's/console=serial0,115200 *//' /boot/firmware/cmdline.txt
       sudo reboot

6. Wait a minute, `ssh USER@duck.local` again, then `python3 duck_senses.py`. Lines with numbers run by, and they change when you tilt the board: good. Ctrl and C ends it.
7. `python3 servos.py look`. Fourteen times it says that a servo does not answer. That is right as long as none is plugged in.
8. Hold the button of the board for three seconds and wait until it is dark. Now it may be built in.

| if | then |
|---|---|
| `duck.local` is not found | Wait some minutes. Is your computer in the same WLAN? Look in your router for a device called `duck` and take its number instead of `duck.local` |
| "The port /dev/serial0 does not open" | Do the lines of step 5 once more, then `sudo reboot` |
| "the belly board does not answer" | The same. If it stays: does the small computer sit right on its socket? |

## 3. Are all fourteen there?

The duck is together, the battery is in. Lay it on its breast. Press the button on its back; it beeps. After a minute or two, on your computer: `ssh USER@duck.local`, then

    python3 servos.py look

You see a line for each joint: where it stands, volts, warmth. It went well when it says "All fourteen are there, and nothing is wrong".

| if | then |
|---|---|
| one does not answer | Look at its cable, and at the cable of the servo before it |
| a whole leg does not answer | Look at the plug on the board. Do the numbers 1 to 5 hang on the left leg, 6 to 10 on the right one, 11 to 14 on the neck? |
| "cannot be understood" | Two servos have the same number |
| "in its shells it can only stand between ..." | A part sits a quarter turn wrong on its disc. Take its four screws out, turn it until it is as in the picture, put them in again |

## 4. Every joint alone

    python3 duck.py try

Set the duck with its belly on something narrow and high, at most 7 cm wide and at least 20 cm high, so that both legs hang free. Or somebody else holds it by its body. The button on its back must stay free.

One joint after the other moves by 8 degrees and comes back. Each time it says first what you will see, such as "the left knee bends". Look, then answer: `y` it was so, `n` it was not, only Enter: once more. At
the end all joints go slowly into the pose in which the duck stands, as in [the picture](../skin/duckling.png).

| if | then |
|---|---|
| another joint moved | Two servos have each other's number. Give both the right one, as in 1 |
| it was the joint that was named, but it went the other way | Its servo sits the wrong way round, see the table in 1. Or the cables of the two legs are exchanged |
| nothing moved | The screw in the middle of its disc is loose, or the disc without teeth sits on this side |

**Do not let it walk before all fourteen are right.**

## 5. The legs are put right

    python3 servos.py trim

A few degrees are always wrong: play in the holes, a disc not quite straight. If the sole of a foot does not stand level under the body, the duck falls. The program finds out by how much, and puts it right in the servos.

1. Lay a thick, flat book on a table. It has to lie level: look with a spirit level or with a telephone.
2. The program says which foot. Put only this foot on the book; the other one hangs beside it. Press the body down softly until the whole sole lies flat. Hold still. Enter.
3. Then the other foot. Then both once more.
4. It says by how many degrees each foot is wrong, and asks. Answer `y`. It changes the servos and measures again.

It went well when it says less than one degree for both feet.

| if | then |
|---|---|
| "It moved" | Hold it more quietly, both elbows on the table |
| "The last two times differ" | The sole did not lie flat, or the book bends |
| "That is too much for a trim" | A part sits wrongly on its disc. Compare both legs with the picture |

## 6. LEVEL

LEVEL tells the board what is upright. It believes the pose in which the duck stands at that moment. **So never press it before 5 is done:** what is wrong with the legs then, stays in.

1. `python3 duck.py walk`, hold the duck, Enter. When it says that it stands: put it on a level floor and take your hands off. Press no key.
2. Push a stick, 3 to 4 mm thick, through the small hole low on the right of its breast, until the button behind it clicks. Hands off.
3. After three seconds: two tones, the second one higher. Good. Two equal low tones: it was not quiet, once more.
4. `q`: it lies down.

You do this once in the life of the duck. Has somebody pressed it too early? Go on all the same: in the simulator the duck then leaned a little, and walked.

## 7. Walking

For the first time: a floor that is level and not slippery, no edge within two metres, somebody with both hands near the duck.

    python3 duck.py walk

1. Hold the duck by its body, its feet just above the floor. Enter. It slowly takes its pose.
2. It says that it stands. Put it down and take your hands off.
3. The keys:

| key | |
|---|---|
| `w` or arrow up | ahead |
| `a`, `d`, or arrows left and right | turn on the spot |
| space | stand |
| `q` | lie down, joints limp, end |

Hold the key, or press it again and again. Three seconds after the last press it stands by itself. It cannot walk backwards and not sideways.

It is well when it takes small steps and gets ahead by about 8 cm in a second, as it does in the simulator.

| if | then |
|---|---|
| it treads, but does not get ahead | One leg is not right. Do 5 once more |
| it leans, or falls to the same side each time | The same. Then 6 |
| it falls backwards or ahead as soon as it only stands | The same |
| "Servo ... still holds" when it ends | Press the button on its back once: then all joints are limp |

**What it does by itself:**

| when | the duck |
|---|---|
| you press the button on its back | all joints are limp at once. Hold it! Press again: it slowly takes its pose. Then press a key anew |
| the battery is low | says so, and walks on for about a quarter of an hour; then it lies down |
| the button is held for three seconds, or the battery is empty | lies down, ten seconds later everything is off |
| the window is closed, the program is stopped or fails | lies down |
| the WLAN is gone | stands after three seconds. Take it up and press the button |
| a servo or the board does not answer | stands; if it lasts for more than a second or three, it lies down and says which one |
| the small computer is too slow | says how often it was late and by how much. If it says so all the time, tell us: nobody has measured this on a real one |
| it has fallen | all joints limp. Pick it up, begin again |

When it is not in use: pull the charger out, hold the button for three seconds, wait until it is dark.

## Why it is like this, and what was measured

**How the disc stands.** When all servos stand at their middle (2048 of 4096 steps), all joints are straight, and then the four holes of each toothed disc lie in line with the case, like a +. That comes from the
places of the screws in [frame.json](../frame/frame.json), and for the ankles from the holes of the feet. The shaft has 25 teeth (the maker's specification of the STS3215, page 7), one every 14.4 degrees, the holes come again every 90. So whoever tries all four quarter
turns gets the disc to within 1.8 degrees instead of 7.2; 1.8 degrees are 0.3 mm at its rim. But that is not needed: the servo can move its middle by 0.09 degrees at a time. Any tooth will do, and the ruler says what is left.

**Why hips, knees and ankles turn on after that.** The pictures show the leg bent, the knee by 78 degrees. The holes of a disc fit again after every quarter turn. With the servo at its middle, the nearest place that fits is 12
degrees off the picture, and the knee would be a quarter turn wrong.

**How exact it has to be.** Ducks with wrong joints in MuJoCo, a program that reckons how bodies move; each walks for 8 seconds. `python errors.py signs` and `python errors.py discs 40` count it again.

| every joint wrong by, to a side that chance picks | topples while it only stands | falls when it walks ahead | falls when it turns | ahead, in the middle |
|---|---|---|---|---|
| 0 degrees | no | no | no | 0.58 m |
| 1 | 0 of 24 | 0 of 24 | 0 of 48 | 0.55 m |
| 2 | 2 of 24 | 1 of 24 | 0 of 48 | 0.51 m |
| 4 | 7 of 24 | 9 of 24 | 12 of 48 | 0.08 m |
| 7 | 16 of 24 | 17 of 24 | 34 of 48 | it goes back |

| how the toothed disc goes on | topples while it only stands | falls when it walks ahead | falls when it turns | ahead, in the middle |
|---|---|---|---|---|
| on any tooth | 18 of 40 | 13 of 40 | 17 of 80 | 0.34 m |
| the same, then `trim` | 4 of 40 | 3 of 40 | 1 of 80 | 0.49 m |
| the best of four quarter turns | 2 of 40 | 0 of 40 | 0 of 80 | 0.50 m |
| the same, then `trim` | 0 of 40 | 0 of 40 | 0 of 80 | 0.58 m |
| put right by eye | 7 of 40 | 2 of 40 | 1 of 80 | 0.50 m |
| the same, then `trim` | 0 of 40 | 0 of 40 | 0 of 80 | 0.58 m |
| put right with a ruler | 0 of 40 | 0 of 40 | 0 of 80 | 0.53 m |
| **the same, then `trim`: this is what we ask for** | 0 of 40 | 0 of 40 | 0 of 80 | 0.58 m |

Counted in with the discs: 1.1 degrees to either side of play of the screws in the printed parts and half a degree in the gears. That a person's eye is right to 2 degrees and a ruler to 0.7 is an estimate. So with the ruler it
walks even without `trim`. We ask for both: `trim` also finds what went wrong on the way.

**What counts is the sole.** Hip pitch, knee and ankle of a leg together say how the sole stands under the body. When these three added up to nothing, no walk ended in a fall with 4 degrees on every joint (48 walks). Errors in neck
and head alone never made it fall. So `trim` measures only the sole, with the sensor on the board and one foot on a level book, and takes a third of the error out of each of the three joints. It does not see which of them it was, nor a leg that is turned or stands
askew sideways.

**Which way the servo counts when its middle is moved** (register 31). The maker's table does not say. Our model, rustypot and LeRobot say: more there makes the position smaller. An old script of the public robot reckons the other way
round, and says of itself that this is not understood. So the program asks each servo: it writes 512 steps more, looks, writes the old value back.

**How the servo counts its speed** (register 18). It can count single steps or fifties. The maker does not publish what a new one is set to. The network has to hear single steps: with fifties the duck got 0.36 m ahead in 8 seconds and not 0.75. `number` looks, puts it right and says so.

**Adapter or board.** `number` and `middle` need the adapter: the board passes on answers only from the numbers that belong to a limb, 1 to 5 from the left leg and so on, so a new servo with its number 1 would be heard at no other place.
`look`, `trim`, `try` and `walk` go through the board. While the joints are limp it keeps back what would move them, and says "understood" all the same; so our programs read everything back.

**Stopping.** When its joints simply stayed as they were in the middle of a step, the duck fell 11 times out of 54. So it treads on the spot for a second before it stands. If it does not know how its body or a joint stands,
because the board or a servo is silent, it goes back into its pose at once, as fast as it walks. If the program is killed, a second one, which waits beside it, does the same and lays the duck down. In MuJoCo
we stopped it in six ways, each 18 times: while it walked ahead and turned to either side, at six moments of a step. It never fell, and leaned by 13.5 degrees at most.

**LEVEL too early.** Soles that are wrong by the same angle on both sides, 3 degrees one way or up to 8 the other, and LEVEL pressed in that pose: 18 walks, no fall. With 4 degrees or more the one way the duck topples before anybody gets to press.

**What was tried on what**

| | |
|---|---|
| numbers, no servo, two, two with the same number, another speed, the middle, a hand in the way | the servo as Nihilo simulates it |
| an offset that counts the other way, an adapter that hears itself, the servo for 7.4 V | a stand-in |
| `trim` | the duck in MuJoCo: soles off by +6.5 and -5.0 degrees, afterwards by less than 0.1 |
| `try` | the words against the joints in MuJoCo, all fourteen |
| `walk`, stopping, `kill -9`, a line that breaks | the duck in MuJoCo, and a serial port with a real clock |
| `look`, `walk`, the button, moving a middle through the board | the whole simulated duck with its board |

**Not tried:** a real servo, adapter, board or Raspberry Pi. The commands for the card in 2. Whether the small computer is fast enough: on the computer of these tests the program needs 1.1 of every 20
milliseconds, and it says itself when it is late. Whether hands and a ruler get as near as we think.

`python -m unittest test_first` repeats the tests; its first lines say what it needs.
