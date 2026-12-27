"""Says what the board of the arm does and why: python why.py <serial port>

LeRobot does not tell when the board holds the arm. One program at a time can have the port, so end that one first."""
import sys

import rustypot  # comes with lerobot[feetech]

BOARD = 200  # its number on the bus of the servos
STATE, LAST, MILLIVOLTS = 16, 19, 22  # registers, see fw/guard.h
STATES = ["the servos have no supply", "lets the computer lead", "holds the arm", "lets the arm sink"]
WHYS = {
    1: "the emergency stop is pressed, or its cable is off",
    2: "the supply was too low, or gone",
    3: "the supply was too high",
    4: "all servos together took too much",
    5: "a short circuit behind the switch",
    6: "servo {} pushed against something",
    7: "servo {} is too warm",
    8: "servo {} answers no more",
    9: "answers of servo {} arrive damaged: a bad cable, or two servos with this number",
    10: "servo {} reports a fault of its own",
    11: "USB was pulled while the arm moved",
    12: "somebody asked for it, with the button or a program",
    13: "the monitor of the supply does not answer",
    14: "the board has started anew",
    15: "the supply broke down under what the servos took",
    16: "the switch does not open: nothing on the board can stop the arm. Pull the plug",
    17: "servo {} is not made for this supply",
    18: "the supply is none of 9 V to 12.6 V",
    19: "for too long more than one socket bears",
    20: "the two ways to stop do not agree: a contact of the button, its cable or a switch is broken. Pull the plug",
}


def reason(why, servo):
    return WHYS.get(why, f"reason {why}, which this program does not know").format(servo)


def connect(port):
    return rustypot.Sts3215PyController(port, 1000000, 0.1)


def tell(board):
    state, why, servo = board.read_raw_data(BOARD, STATE, 3)
    last, last_servo = board.read_raw_data(BOARD, LAST, 2)
    low, high = board.read_raw_data(BOARD, MILLIVOLTS, 2)
    print(f"the board {STATES[state]}" if state else STATES[0], end="")
    print(f": {reason(why, servo)}" if why else "")
    if last and not why:
        print(f"last stop: {reason(last, last_servo)}")
    print(f"supply {(low + 256 * high) / 1000:.1f} V")


if __name__ == "__main__":
    tell(connect(sys.argv[1]))
