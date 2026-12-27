"""Pictures of the car's page: the board as it is drawn, and the tables of light as pictures that a browser can read.

    pictures.py GIVEN WORK OUT
"""
import sys
import numpy as np
from PIL import Image, ImageFilter

given, work, out = sys.argv[1:4]

top = Image.open(f'{given}/board-top.png').convert('RGB')
top.save(f'{out}/car-board.webp', quality=92, method=6)


def sheet(raw, width, height, across, name, quality, soft=0):
    """Tables side by side, `across` in a row. The first one is the light of the room, the others are the window from all sides."""
    tables = np.fromfile(raw, np.uint8).reshape(-1, height, width)
    rows = -(-len(tables) // across)
    all_ = np.zeros((rows * height, across * width), np.uint8)
    for i, t in enumerate(tables):
        y, x = divmod(i, across)
        # So few rays leave steps in soft shadows. This takes them away.
        all_[y * height:(y + 1) * height, x * width:(x + 1) * width] = Image.fromarray(t).filter(ImageFilter.GaussianBlur(soft)) if soft else t
    Image.fromarray(all_).convert('RGB').save(f'{out}/{name}', quality=quality, method=6)
    Image.fromarray(all_).save(f'{work}/{name}.png')


sheet(f'{work}/board.raw', 200, 240, 5, 'car-board-light.webp', 88)
sheet(f'{work}/floor.raw', 192, 192, 11, 'car-floor-light.webp', 88, soft=1.1)
