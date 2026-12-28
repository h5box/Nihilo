# The board in the belly of the duck, fourth round

**Night of 27 December: you can order.** The long run has made the files for the factory, of the board and the program described here. It attacked them 674 times from the beginning, and nothing broke that had to stay whole. 61 of these attacks it did not judge, and says so, because no story would show a difference: most of them are servos at -20 or 100 degrees and the sensor at the ends of its range. One thing is still being worked out: how finished boards are tested one by one. The order need not wait for it; `order.md` gets a chapter more then, and there will be a directory `test`. Until then do what stands under "When a finished board lies on your table".

**Put right on the night of 26 December:** until then minus and data were exchanged at all five servo sockets. A bought cable would have put the minus of the servos on the data wire, and nobody had noticed, neither the program nor I nor the judge. Nothing else has changed. **Files for the factory that are older than this must not be ordered.**

**Put right in the program on 27 December:** until then the board did not listen when the computer said "let go" while a leg was on its way back into the pose, for two seconds, or for as long as something stood in the way of the leg; and it still answered "understood". Now that leg lets go at once whenever the computer says so, and stays loose until it is given a new goal. The button on the back has always worked. There is an eighteenth story for it, `program_lets_go`, which the old program fails and the new one passes. Parts and layout have not changed.

**The board itself has changed this time: 28 parts more, and a new layout. Its size, its screws, its plugs and their places are as they were; so are the pins of the controller and of the computer, and all that you do with it.** The files for the factory come from the long run on the other computer, which makes board and program together (`nihilo fab`, in this version). It had to attack this new board from the beginning, and has, without a complaint (see above). Take everything from its `device/build/fab`, the program for the boards too: board and program have to come from the same run.
100 x 65 mm, 15 mm thick, 18 mm with the computer on it. **Price: 41.23 US dollars each if you order five** (last time 41.4): parts, boards and soldering at the factory; without shipping, taxes, computer, battery, servos and loudspeaker.
**One thing I do not understand yet:** in the computer the duck walks about a tenth less far on the new board; the section on walking has the numbers.

## The 72 complaints, in your order

**All 72 are answered by a change.** 62 of them I have played again by their names on the new board, each alone, and it bears all 62. The nine about the sensor I have not, they take too long for one evening; I am fairly sure of their cause and have removed it; the long run will tell. Of the three under 6 one I have not played again either.

1. **A wire of the loudspeaker (24).** The worst of them, and I had not seen it: through the amplifier the 12 volts would have got into the 5 volts of the computer, 10.6 instead of 5. New: a switch in each of the two wires. When something above some 7 volts touches one of them, it opens within two millionths of a second, whether the duck is on, off or without its battery; when the wire is gone, the sound comes back by itself. Against the 5 volts there are stronger coils.
2. **The plus of a servo socket (24).** Beside each socket sits a diode through which a leg gives its kick back to the battery. It was made for 1 ampere; such a touch sends 1.9 through it, and 23 for a moment. Now it is one for 5 and 120. And the coil behind the 5 volts now bears 5 amperes for a moment, not 3.9.
3. **The sparks (3).** One small resistor more in each of the three data lines.
4. **The battery that sags (5), and 24 volts (1).** With the charger in and a battery that has fallen far below empty, the charger's breaker went on and off all the time and got too hot. A healthy battery never gets there, its own protection cuts it off at about 8.3 volts. Now the breaker stays on down to 5 volts, and a battery that is lower still is no longer connected at all (each board begins with that somewhere between 2 and 6.5 volts). *24 volts,* the battery of something larger: above 16 volts legs and neck now get no supply, so the servos live too, and the parts that did not bear 24 volts do so now. The duck stays limp; take that battery out.
5. **The sensor (9).** Nothing, you are right. Only one of my stories ends with the left leg shorted, the one in which its cables rub through; it must have been in that one that the run shook the sensor. So the leg stayed off, as it must. What was wrong are the 0.8 degrees: each time the board tried such a leg again, the leg's breaker turned the short circuit into heat for 80 thousandths of a second. Now the board sees after 28 that no volts rise there, and lets go.
6. **Boards whose parts lie at the end (3).** Three different things. A leg that is stuck was let go at once instead of after nine seconds: for the most cautious breakers that are sold its push is too much already. That harms nobody. The story now says for which breaker it holds, the one that lets the most through; there the program lets the leg go after some eight seconds. (I had first written it for an ordinary breaker, and tonight the same complaint came back; now the board with parts at random bears it.) A battery that opened when it was a little too full: that was my mistake about batteries, not one of the board. A real protection then takes no more charge but goes on giving, and so does the one in my stories now. And the green light of the charger was 2 percent darker than I had promised: it is brighter now.
7. **The charger that hums (1), and the wrong speed (2).** *The hum:* the breaker let through more than the small transistor before it bears. It now cuts such a charger off after 0.3 thousandths of a second: green and red. *The wrong speed:* it was not the speed. Whoever speaks to the board while it has no supply sends current into its controller, 4.7 thousandths of an ampere, where it bears one. On your duck that cannot happen, since the computer gets its supply from this board; a larger resistor costs nothing, so I have changed it all the same.

**None of the 72 is left out.** Two of the things that the run tries cannot happen to your duck, the wrong speed and a charger that hums and gives 5 amperes where 2 are printed on it; their cure cost nothing, so they are cured as well.

**The layout is without a complaint:** every connection is laid, no copper gets too warm, and the size is the old one. It took two goes. In the first, a spark into the loudspeaker's socket ran through a millimetre of copper too much before a part takes it, and the breaker of the neck stood half a millimetre beyond the place that I had wished for. This is a draft, `device/build/draft`; the final one is made by the long run, which also knows the currents of all stories.

## When a finished board lies on your table

Do this with each of the five before you build it in. You need the battery and the button on its cable; no computer, no servos.

1. Lay the board flat on the table, parts up. Battery in, press the button. It beeps one to four times (how full the battery is): it lives. A short high tone some seconds later only says that it has lain still. No beep with a charged battery: put the board aside.
2. Press the small button LEVEL on the board shortly (it clicks) and take your hands off. After three seconds comes **one long tone**: at rest the sensor is good.
3. Now three quarter turns by hand, each within a second or two, and after each hold still until it beeps: stand it up on its long edge; roll it on, like a wheel, onto its short edge; lay it down flat again, parts up. A short beep after the first and after the second, **two rising tones after the third: the sensor is good in every direction.** No beep after a turn, or only a short one after the third: begin again at step 2.
4. **Three long low tones,** whenever they come: the sensor is bad. Do it once more from step 2, a little slower. If they come again, do not build this board in. It is one chip, U6 in the picture `device/build/draft/board-top.png`, near the edge "LEFT LEG" (ST LSM6DSV16X, about 3 dollars): somebody with hot air can change it, or the factory gives you another board. Then begin again at step 2. Two equal low tones: the table shook, once more.
5. For the person who knows electronics: with everything switched off, an ammeter in the wire of the battery. Below 0.15 mA is good: at most 13 percent of the battery in three months. More: a part leaks, put the board aside.
6. For them too, on the first board only: switched on, nothing plugged in, hold plus and minus of a leg's socket together with a short wire for a second, twenty times. Each time the 12 volts must come back by themselves within five seconds.
7. And the new switches, on the first board only, before a computer or a loudspeaker is on it: switched on, an oscilloscope or a meter that keeps the highest value on the 5 volts (contacts 2 and 6 of the computer's socket). Touch each of the two contacts of SPEAKER for a second with a wire from the plus of a servo socket. The 5 volts must not go above 5.5.

Then the next section, then the servos.

## Before you plug in the first servo

Take a multimeter, set to 20 V, direct current. Battery in, no servo plugged in; whether the computer is on the board does not matter. Press the button once.

1. Lay the board on the table with the parts up and the edge "LEFT LEG" away from you. Each servo socket has three contacts. **Plus is always the one in the middle, where the board says "+". Minus is the right one at both sockets of the left leg, the left one at both sockets of the right leg, and at the neck the one nearer to you.** The third is data (seen from behind, its solder joint is square).
2. Black tip on minus, red tip on the middle: **10 to 12.6 V, without a minus sign in front**. Then the red tip on the third contact: about 3.3 V. Do this at all five sockets. If there is a minus sign, or nothing, plug nothing in.
3. Now the cable: plug it into the board only and measure the same at its other end. The servo has its plus in the middle as well, so a cable made the wrong way round cannot exchange plus and minus. It exchanges minus and data, and you see it here: **the 3.3 V have to be at the contact beside the cut-off corner of the free plug,** for there the servo has its data (its specification, pages 4 and 6).
4. Hold the button for three seconds, wait until everything is dark, then plug in the servos: 1 to 5 on the two sockets of the left leg, 6 to 10 on the two of the right leg, 11 to 14 on the one for the neck.

## How to use it

- **Press once:** on; it beeps four times when the battery is full, three times above two thirds, twice at about half, once when it wants to be charged (pull the charger out before). **Press again:** within 0.1 seconds all joints are limp, the computer runs on. **And again:** it slowly takes up the pose that the program wants.
- **Hold for 3 seconds:** the joints go limp, the computer is told, ten seconds later everything is off.
- **LEVEL,** the small button on the board: press it once in every duck, **after its legs are put right** ([first steps](../../../plan/duck/first/README.md), 5 and 6): it takes the pose of that moment for level, and what is wrong with the legs then stays in. It stands on a level floor; one short press, hands off. After three seconds two rising tones: it knows how wrong its sensor is and what is level, and has written both down for good. Two equal low tones after half a minute: it was never still, please once more. Three long low tones: the sensor is broken, see the section above.
- **LEVEL never pressed:** then let it stand still for three seconds before its very first walk, until it gives a short high tone. It knows then how wrong its sense of turning is, but not what is level: "up" is off by one degree in most ducks and by three in a few. If it is carried about instead, two falling tones every ten seconds ask you to put it down.
- **Battery low:** two beeps every ten seconds, and the computer is told. About a quarter of an hour of walking later it switches itself off in the same orderly way. A full battery lasts for a good hour of walking.
- **Charging:** plug it in, switched on or off; from empty to full takes some two and a half hours. Green alone: right charger. No light: plus and minus are exchanged in its plug; nothing breaks. A battery that has switched itself off wakes up at the charger, inside the duck.
- **Green and red together:** first read the charger's label. Not 12.6 V 2 A: the wrong one; nothing breaks and nothing is charged. The right one: pull it out for ten seconds and plug it in again. Red once more: pull the battery's plug out of the board. If green now burns alone, the charger is good and the battery is dead. **The same when green burns alone for five hours and the duck goes dark as soon as you pull the charger out.** Such a battery (below some 2 volts a cell) must never be charged again, such cells can catch fire: take it to where old batteries are collected.
- **In the cupboard:** charge it first. In three months the board takes about 7 percent (75 millionths of an ampere: that is what the source promises now, in both places), in a warm cupboard more; the battery loses a little by itself.
- **A worn cable in a leg:** that leg goes dead, everything else goes on. Switch off, change the cable, switch on.

## What you still have to do and to buy

1. **Order the boards:** `device/build/fab/order.md` says step by step what to upload, what to choose and what to look at before you pay. Step 6 matters most: compare the direction of every part on the page with the table, for nobody has seen them in the preview of this factory.
2. **Somebody who knows electronics** writes the program into each board once: the file in `device/build/fab/firmware` of the long run, with an ST-Link, a tool for a few dollars, at the small round spots marked TP on the back (PA13, PA14, PG10 of the controller, 3.3 V, ground).
3. **Solder on the socket with 40 contacts for the computer** (Adafruit 2222, one for each board); the factory does not. Hold the computer against it first.
4. **Raspberry Pi Zero 2 WH**, the one with pins. It lies face down, its own sockets towards the left leg. **The wrong way round destroys it.** Two spacers M2.5, 11 mm high, hold its other side. Touch bare metal before you take it: these 40 contacts are not protected against sparks.
5. **On the computer:** add the lines of `device/pi/config.txt` and copy `device/pi/duck_senses.py` anew, it has changed: its `feel` is what your `program.py` asks for, and `wait_until_measured()` before the first step waits until the board knows its sensor, and refuses to walk if the sensor is broken. Do not feed the computer over USB at the same time.
6. **Cables:** five servo cables 5264-3P (each leg two, **use both**, two or three servos on each; one for the neck); **an extension for the charger, socket and plug 5.5 x 2.1 mm, no longer than 1.5 m, for 2 A or more**, its socket in the left side of the body; a button with a plug XH 2P; a loudspeaker of 8 ohm with a plug PH 2P; four screws M3.
7. **Into the belly,** after the servos have their numbers and middles and the computer its card: parts ahead, the edge "RIGHT LEG" up; "UP ^" is printed there. How it goes on stands in the [first steps](../../../plan/duck/first/README.md), from 3: are all fourteen servos there, every joint alone, the legs put right, and only **then** LEVEL: two rising tones.

## How it walks on this board

Your finished program and your body, on the simulated board. The program knew which way is up and how fast it turns only from what the board told. "Sensor": what I made it wrong by, about and along every axis; 12 mg, the usual error for "up", is 0.7 degrees.

| | sensor | LEVEL | way in 7 s | turned | fell | answers missed | "up" wrong at most | in the middle |
|---|---|---|---|---|---|---|---|---|
| **ahead, the usual error, on the new board** | 1°/s, 12 mg | never | 0.62 m | 9° to the left | no | 0 / 5600 | 1.7° | 0.9° |
| **ahead, on the new board** | 2°/s, 12 mg | never | 0.63 m | 9° to the left | no | 0 / 5600 | 1.7° | 0.9° |
| the same on the board before | 1°/s, 12 mg | never | 0.69 m | 4° to the right | no | 0 / 5600 | 1.5° | 0.8° |
| ahead | 2°/s, 12 mg | never | 0.76 m | 5° to the left | no | 0 / 5600 | 1.4° | 0.7° |
| ahead | 2°/s, 12 mg | pressed | 0.73 m | 1° to the left | no | 0 / 5600 | 1.3° | 0.4° |
| ahead | 10°/s, 12 mg | never | 0.71 m | 12° to the left | no | 0 / 5600 | 1.8° | 0.8° |
| ahead | 10°/s, 36 mg | pressed | 0.76 m | 1° to the left | no | 0 / 5600 | 1.4° | 0.7° |
| turns to the right on the spot | 2°/s, 12 mg | never | 0.00 m | 186° to the right | no | 0 / 5600 | 1.7° | 0.9° |

The first two rows have walked on the new board, all others on the board before. **On the new board the duck goes about a tenth less far.** Three walks on it gave 0.62, 0.63 and 0.64 m, each time 9° to the left; seven on the board before 0.67 to 0.76 m, from 4° to the right to 23° to the left. Volts, answers and "up" are the same on both. With only the old resistors put back into the data lines it goes 0.73 m, with only the old diodes at the legs 0.68 m, as before. So no single part is to blame, and the gait seems to answer to the smallest change; that is my guess, and not proved. 5 volts for the computer: 4.99–5.01. Battery 11.7 V at the lowest, legs and neck 11.5 V. In none of them did it lean by more than 17 degrees. That it drifts a few degrees to one side is its gait: of the sensor's error 0.2 degrees a second are left, about one degree in seven seconds.
To repeat it, with the Python in which `duck2/on_board.py` runs: `export PYTHON=../python`, then

    device/walk/walk.sh ahead 1
    device/walk/walk.sh quiet 1 0.01:imu.noise=0        # the third on the new board: a sensor without noise
    SENSOR="2 12" device/walk/walk.sh fault2 1
    SENSOR="2 12" device/walk/walk.sh fault2_level 1 LEVEL
    SENSOR="10 12" device/walk/walk.sh fault10 1
    SENSOR="10 36" device/walk/walk.sh fault10_level 1 LEVEL
    SENSOR="2 12" device/walk/walk.sh right 1 --ahead 0 --turn -0.5

Not walked with the new program: turning to the left, a nearly empty battery, a whole minute (you had that with the old one). The two walks ahead with 2°/s on the board before ran on the program just before its last small change; on three recorded walks that change makes no difference.

## Where I decided for you, and what nobody has tried

- **What the new switches leave open.** When 5 volts, not 12, touch a wire of the loudspeaker in the middle of a quack, the amplifier stops by itself again and again until the wire is gone, and its coil gets some 6 amperes for some millionths of a second, where its maker names 5: that costs a coil nothing but part of its effect. And the 40 contacts of the computer are not protected, as before.
- A battery from something larger, 24 volts: I let the duck stay limp, not the board go dark; so its computer can still be asked what is wrong.
- Your wish has seven blocked servos, which take 19 A, and a battery that cuts everything off above 15 A. Both at once cannot be had. So each leg and the neck have a breaker of their own, and a blocked leg goes limp for a moment. If all together ever want more than 12 A, the board lets go of the leg that takes most.
- What LEVEL finds askew I count half as an error of the sensor and half as the way the board is built in; nobody can tell the two apart from one pose, and so a mistake is never larger than half of it. LEVEL puts right up to three times the usual error of "up" (36 mg, 2 degrees along each axis). A sensor that is wrong by more than 45 mg or 10 degrees a second is called bad by the test on the table.
- Pins of the computer: 8 and 10 the servos, as in your program; 21, 23, 24 up, turning and volts; 11 "I am switching off", 15 "battery low"; 7, 12, 35, 40 the loudspeaker. Battery low is 10.35 V, switching off 9.6 V.
- What has been played on this board: all seventeen stories that I have made of your four letters (the scenarios in `device/hw/main.nhl`); all seventeen came out right. Of the attacks: 62 of your 72, and 2 beside them that the change might have made worse, sparks and wires at the loudspeaker's socket; it bears them all. All but one of these attacks came before the last two small changes, two resistors and the way one diode is described; the stories have been played after them. On battery and charger alone, cut out of the board, 45 more: 43 are borne; in two a capacitor gets 15 percent more current than its maker allows, as it does there with the old circuit, while the old board as a whole never had it. Not yet: the other five hundred and more, which the old board bore. The long run plays them all.
- All of this is calculated; no board exists yet. Not tried at all: a real sensor, a real Raspberry Pi with `duck_senses.py`, the sound of the loudspeaker, radio beside the board, how worn wires really touch, and a real battery whose protection has opened.
