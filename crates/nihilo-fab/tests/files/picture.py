"""Draws both sides of a board from its files alone, as it will look.

    picture.py <directory of the files> <width> <height> <step in mm> <output.png>"""
from raster import *

folder, size, step, out = sys.argv[1], (float(sys.argv[2]), float(sys.argv[3])), float(sys.argv[4]), sys.argv[5]
named = {n.rsplit("-", 1)[-1] if n.endswith(".drl") else n.rsplit(".", 1)[-1]: os.path.join(folder, n) for n in os.listdir(folder)}
layer = {kind: draw(read(path)[0], size, step).on for kind, path in named.items()}

# Inside the outline: what cannot be reached from the corner of the picture.
from scipy import ndimage

inside = ndimage.binary_fill_holes(layer["GKO"])
holes = layer["PTH.drl"] | layer["NPTH.drl"]
sides = []
for side in "TB":
    copper, bare, ink = (layer[f"G{side}{kind}"] for kind in "LSO")
    picture = np.full(copper.shape + (3,), 235, np.uint8)
    for where, colour in [
        (inside, (0, 92, 48)),
        (inside & copper, (24, 130, 74)),
        (inside & bare, (190, 170, 110)),
        (inside & bare & copper, (205, 205, 210)),
        (inside & bare & copper & layer[f"G{side}P"], (150, 150, 160)),
        (ink, (255, 255, 255)),
        (holes, (20, 20, 20)),
        (layer["PTH.drl"] & ~bare, (12, 60, 35)),
    ]:
        picture[where] = colour
    # Rows count downwards in a picture. The bottom is shown as seen after turning
    # the board over.
    sides.append(picture[::-1] if side == "T" else picture[::-1, ::-1])
Image.fromarray(np.concatenate(sides, axis=1 if size[0] <= size[1] * 1.6 else 0)).save(out)
