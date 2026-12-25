"""Does what the button on the board does after a stop: python go_on.py <serial port>

Look at the arm first. A program that sends goals moves it from then on, at 31 degrees/s until the arm has caught up."""
import sys
import time

from why import BOARD, connect, tell

COMMAND, CLEAR = 32, 1  # register, see fw/guard.h

if __name__ == "__main__":
    board = connect(sys.argv[1])
    tell(board)
    board.write_raw_data(BOARD, COMMAND, [CLEAR])
    time.sleep(0.5)  # it looks at the supply before the servos get it
    tell(board)
