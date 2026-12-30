"""Sizes that more than one piece has to know. Millimetres.

The machine: x to the right, y the way the air goes, z up; 0 is the middle of the foot, on the table.
The tube: x, y across, y up, u the way the air goes, 0 where it comes in. Seen against the air x is to the right, as on the
drawing of the motor board."""
from manifold3d import Manifold

AXIS = 137.0  # height of the axis of the tube: the waist can only begin above the cells
INLET, LIP = -29.0, 42.0  # the plane of the inlet and the front edge of the shell, along y
FOOT = 6.0  # height of the foot; the shell begins GAP above it
GAP = 0.4

# Along u.
FACE = 0.3  # the guard
SHAFT, CROWN, BASE = 4.8, 18.3, 37.0  # the motor: end of its shaft, top of its bell, where it is screwed on
ROTOR = 32.5  # end of what turns
SEAT, BOARD, BACK = 40.6, 44.6, 46.2  # back of the seat of the motor, the two sides of the motor board
END = 52.5  # hub, vanes and tube of the stator end here
# Radii.
BORE, TUBE, ROOM = 26.5, 28.0, 28.25  # the way of the air, the tube of the stator, the hole for it in the shell
HUB, TIP = 16.5, 26.0

BLADES, VANES = 13, 11

# The handle.
CELL = 9.3, 65.2  # radius and length of a cell 18650: Molicel INR-18650-P30B, registry/battery/cells
CELLS = [(-9.45, -6.26), (9.45, -6.26), (0.0, 10.11)]  # 0.3 between them
CELLS_AT = 5.8  # their lower ends
SLIM = 20.0, 102.0, 3.0  # width, height, corners of the board in the handle
SLIM_AT = 2.0, -17.9, 1.0  # its lower edge, its outer side, its thickness
BUTTON, LIGHTS, PITCH = 87.0, 101.5, 3.4  # height of the button and of the five lights, from light to light
SCREWS = [(-11.41, 5.79), (11.41, 5.79)]  # of the foot, between the cells


def placed(m: Manifold):
    """From the axes of the tube to those of the machine."""
    return m.transform([[-1, 0, 0, 0], [0, 0, 1, INLET], [0, 1, 0, AXIS]])
