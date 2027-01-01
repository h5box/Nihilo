# Door sign

> "I want a sign beside the door of each of our meeting rooms, one that looks like paper. It says what goes on in the room, until when, and
> what comes next. Whoever finds the room empty presses a button and has it for half an hour. Nobody wants to lay cables or change batteries:
> half a year on a charge, and then any USB-C charger. It should be thin, hold by itself on a steel door frame, and stand on a desk, too."

A 4.2 inch electronic paper, two buttons below it whose meaning stands above them, WLAN, a flat cell of 500 mAh. It asks a small program in the
same network for its page, says when it could not, and sleeps.

**This device has never been built.** What follows was computed by `nihilo`.

## Use

1. Flash the module `radio` with Espressif's ESP-AT for the ESP32-C3-MINI-1 and the controller with `build/fab`'s image, stick the glass in, put the
   cell on its plug. **Measure the plug of the cell first**: some are sold with plus on the other contact (C082).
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

`sim` plays four hours at a door, with one visit to the server and one new picture, which would be six new pictures a day. The sign draws 29 uA in
the mean, asleep 14, and a full cell of 500 mAh lasts 713 days at that. `limits` asks for 6600 hours. Nobody computes what a cell loses by itself: with
5 % in a month, an estimate, and the 450 mAh that its maker guarantees, half a year takes some 260 mAh of it.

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
- Above 50 C or below 0 C the glass must not work; the cell may be charged from 0 to 45 C. Nobody measures that here.
