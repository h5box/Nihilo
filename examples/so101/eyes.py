"""Stands in for the computer that the camera hangs on: passes the pictures of the simulated one on as LeRobot's own
`lerobot.cameras.zmq.image_server` does for a real one. Before that it switches the supply of the arm on.

    nihilo dev --ports                                     in this directory, and then, beside it,
    PYTHONPATH=../../python python3 eyes.py [5555]         with `websockets`, `pyzmq`, `numpy` and `opencv-python`
"""

import base64
import json
import pathlib
import sys
import time

import cv2
import numpy
import zmq
from nihilo_gym import Live

RATE = 10  # pictures a simulated second, or as many as this computer draws

if __name__ == "__main__":
    out = zmq.Context().socket(zmq.PUB)
    out.bind(f"tcp://127.0.0.1:{sys.argv[1] if len(sys.argv) > 1 else 5555}")
    with Live(pathlib.Path(__file__).parent) as live:
        live.play("lerobot")
        live.gives()
        camera = live.about["cameras"]["eye"]
        live.sees("eye", mode=1, one_in=round(camera["modes"][1]["rate"] / RATE))
        begun = False
        while True:
            live.waits()
            if not begun:
                # Whoever asks LeRobot for pictures before there are any is refused after a second.
                print(f"pictures at {out.LAST_ENDPOINT.decode()}", flush=True)
                begun = True
            _, width, height, pixels = live.pictures["eye"]
            picture = numpy.frombuffer(pixels, "u1").reshape(height, width, 3)
            # Half as wide and as high: a picture for a network, and less noise. LeRobot hands over red first and reads it back so.
            small = cv2.resize(picture, (width // 2, height // 2), interpolation=cv2.INTER_AREA)
            jpeg = base64.b64encode(cv2.imencode(".jpg", small, [cv2.IMWRITE_JPEG_QUALITY, 80])[1]).decode()
            out.send_string(json.dumps({"timestamps": {"eye": time.time()}, "images": {"eye": jpeg}}))
