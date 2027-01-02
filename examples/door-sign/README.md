# Door sign

> "I want a sign beside the door of each of our meeting rooms, one that looks like paper. It says what goes on in the room, until when, and
> what comes next. Whoever finds the room empty presses a button and has it for half an hour. Nobody wants to lay cables or change batteries:
> half a year on a charge, and then any USB-C charger. It should be thin, hold by itself on a steel door frame, and stand on a desk, too."

A 4.2 inch electronic paper, two buttons below it whose meaning stands above them, WLAN, a flat cell of 500 mAh. It asks a small program in the
same network for its page, says when it could not, and sleeps.

**This device has never been built.** What follows was computed by `nihilo`.

## Use

1. Flash the module `radio` with Espressif's ESP-AT for the ESP32-C3-MINI-1 and the controller with `build/fab`'s image, stick the glass in. Cut
   the plug off the cell, one lead after the other, and solder the leads to the holes `+` and `-`, minus first. There is no socket on purpose: one
   takes a pack of 7.4 V, too, and cells are sold with plus on either contact. Exchanged leads do no harm, the sign just stays dark without a cable.
2. Plug the sign into a computer and open its serial port. Press Enter, then type `help`:

       network our-wlan
       password the password of it
       server 192.168.1.20
       sign 7
       now

   It answers what went wrong in words: the network is not there, it refuses the password, the server cannot be reached, it does not answer.
3. On the computer with that address: `python3 server/door_server.py rooms.ini`. The head of that file shows what stands in `rooms.ini`. Each room has an
   iCalendar file, which whatever keeps your calendar has to write, and a file for what people book at the door.

Everybody in the network can ask the server and can pretend to be a sign, and the page travels in the clear. The name and the password of the network
stand readable in the flash of the sign. Give signs a network of their own.

## How long it lasts

`sim` plays an hour at a door, with one visit to the server and one new picture: 24 pictures a day. At that a full cell of 500 mAh lasts 289 days.
Asleep the sign draws 14 uA. With six pictures a day, four hours played once in the same way, it was 29 uA in the mean and 713 days. `limits` asks
for 6600 hours of the busy hour. Nobody computes what a cell loses by itself: with 5 % in a month, an estimate, and the 450 mAh that its maker
guarantees, half a year with six pictures a day takes some 260 mAh of it.

Each visit that finds no network costs up to 0.5 mAh. A server that is away for good empties the cell in half a year, too.

## What it says when something is wrong

| | |
|---|---|
| The network or the server is away | After the second visit without a page (five minutes later), or at once if somebody pressed a button: a box "Not up to date", with the reason. It asks again after 5, 10, 20 minutes, and every six hours in the end |
| The cell is nearly empty (3.45 V) | "Not up to date: the battery is empty", and the radio stays off until a cable comes |
| The program stands | The watchdog starts it again after 30 s, and it fetches its page |

## What it does not do

- Meetings that repeat are not worked out by the server. The calendar has to export them one by one.
- It hears nothing between its visits. A meeting that is added at 10:00 and begins at 10:05 stands on it when it asks the next time, six hours later at the
  latest, or when somebody presses a button.
- The time of a visit is some 1 % off. Therefore the server lets it come early, and then once more.
- The antenna lies 4 mm in front of whatever the sign hangs on. Espressif wants 15 mm of air around it: on steel it will reach less far, and nobody
  has computed how much. Try it at the door first.
- Nobody has measured what it radiates. The estimate of `nihilo fab`, which is an upper one, puts the wires of the paper below the limit for homes and the converter
  that makes its 20 V at 43 and 44 dBuV/m, where 40 are allowed. That one runs for the three seconds of a picture. Whoever sells the sign has to have it measured.
- Above 50 C or below 0 C the glass must not work; the cell may be charged from 0 to 45 C. Nobody measures that here.
