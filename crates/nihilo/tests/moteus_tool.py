"""moteus_tool of mjbots (https://github.com/mjbots/moteus, Apache-2.0) as it comes from its own package, on a
simulated controller. Its firmware is not changed either.

    moteus_tool.py info <nihilo> <directory of the device>        what the controller is
    moteus_tool.py calibrate <nihilo> <directory of the device>   the whole calibration, then the supply goes away, and
                                                                  the controller turns with what it has kept
    moteus_tool.py inductance <nihilo> <directory of the device>  what it takes for the inductance when it turns the
                                                                  voltage round every 6, 8 and 12 periods

The tool knows nothing of the simulation: it waits with asyncio, and the loop that it waits in takes its time from the
simulation instead of from the clock on the wall. A frame gets to it at the end of the millisecond in which it came, as if
over USB. The last line of the output is JSON.
"""

import argparse
import asyncio
import json
import pathlib
import selectors
import subprocess
import sys
import time

import moteus
from moteus import moteus_tool, transport_factory
from moteus.transport_device import Frame, TransportDevice

TICK = 0.001


class Simulation:
    def __init__(self, program, directory):
        self.process = subprocess.Popen([program, "-C", directory, "step"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.now, self.to_send, self.rest, self.adapter = 0.0, "", "", None
        self.process.stdout.readline()

    def step(self, seconds, **stimuli):
        send = {"hub": self.to_send.encode().hex()} if self.to_send else {}
        self.to_send = ""
        request = {"do": "step", "seconds": seconds, "send": send, "set": stimuli}
        self.process.stdin.write(json.dumps(request).encode() + b"\n")
        self.process.stdin.flush()
        answer = json.loads(self.process.stdout.readline())
        assert "error" not in answer, answer
        self.now += seconds
        *lines, self.rest = (self.rest + bytes.fromhex(answer["heard"].get("hub", "")).decode()).split("\n")
        return [line.strip() for line in lines if line.strip()]

    def supply(self, volts):
        self.step(TICK, **{"logic.volts": 3.3 if volts else 0, "source.volts": volts})
        self.step(0.1)


class Selector(selectors.SelectSelector):
    """Nothing happens outside of the simulation, so whoever waits lets it go on."""

    def __init__(self, simulation):
        super().__init__()
        self.simulation = simulation

    def select(self, timeout=None):
        s = self.simulation
        if timeout is not None and timeout <= 0:
            return super().select(0)
        end = float("inf") if timeout is None else s.now + timeout
        while end - s.now > 1e-9:
            if lines := s.step(max(min(TICK, end - s.now), 1e-6)):
                for line in lines:
                    s.adapter.heard(line)
                break
        return []


class Adapter(TransportDevice):
    """What the python-can device of the package is to an adapter, this is to the node on the simulated bus."""

    def __init__(self, simulation):
        super().__init__()
        self.simulation = simulation
        simulation.adapter = self

    def empty_bus_tx_safe(self):
        return True

    def heard(self, line):
        number, data = line.split("##")
        # The first digit holds the flags, bit 0: the data came at the higher rate.
        frame = Frame(int(number, 16), bytes.fromhex(data[1:]), len(data) // 2, len(number) > 3, True, bool(int(data[0], 16) & 1), self)
        asyncio.get_running_loop().create_task(self._handle_received_frame(frame))

    async def send_frame(self, frame):
        filled = frame.data + bytes.fromhex(self._padding_hex) * (self._round_up_dlc(len(frame.data)) - len(frame.data))
        number = f"{frame.arbitration_id:0{8 if frame.is_extended_id else 3}X}"
        self.simulation.to_send += f"{number}##{int(frame.bitrate_switch)}{filled.hex().upper()}\n"

    async def transaction(self, requests, **_):
        waiting = []
        for request in (r for r in requests if r.frame_filter is not None):
            answered = asyncio.get_running_loop().create_future()

            async def handler(frame, request=request, answered=answered):
                if not answered.done():
                    request.responses.append(frame)
                    answered.set_result(None)

            waiting.append((self._subscribe(request.frame_filter, handler), answered))
        try:
            for request in requests:
                await self.send_frame(request.frame)
            await asyncio.gather(*[answered for _, answered in waiting])
        finally:
            for subscription, _ in waiting:
                subscription.cancel()


class Factory:
    PRIORITY = 0
    name = "simulated"

    def __init__(self, simulation):
        self.simulation = simulation

    def is_args_set(self, _):
        return True

    def __call__(self, _):
        return [Adapter(self.simulation)]


async def turns():
    """5 turns in a second for one second, by the library that programs use. What it says of itself at the end."""
    controller = moteus.Controller()
    # From the factory it stays within a hundredth of a turn, docs/protocol/registers.md, fault 39.
    for limit in ("position_min", "position_max"):
        await moteus.Stream(controller).command(f"conf set servopos.{limit} nan".encode())
    await controller.set_stop()
    for _ in range(50):
        state = await controller.set_position(position=float("nan"), velocity=5.0, query=True)
        await asyncio.sleep(0.02)
    values = state.values
    await controller.set_stop()
    return {"velocity": values[moteus.Register.VELOCITY], "fault": values[moteus.Register.FAULT]}


async def inductance(volts=0.45, supply=24):
    """The step of the calibration that measures it, for a twentieth of its second each. The first begins from rest."""
    options = argparse.Namespace(verbose=False, can_prefix=0, diagnostic_channel=1)
    stream = moteus_tool.Stream(options, 1, None)
    stream.firmware = await stream.read_data("firmware")
    await stream.command("conf set motor.poles 14")
    sleep, out = asyncio.sleep, {}
    asyncio.sleep = lambda seconds: sleep(seconds / 20)
    for periods in (6, 8, 12):
        climb, applied = await stream._test_inductance_period(volts, supply, periods)
        out[periods] = applied / climb
    asyncio.sleep = sleep
    await stream.command("d stop")
    return out


async def kept(name):
    stream = moteus.Stream(moteus.Controller())
    return float(await stream.command(f"conf get {name}".encode(), allow_any_response=True))


def main():
    what, program, directory = sys.argv[1:]
    s = Simulation(program, directory)
    loop = asyncio.SelectorEventLoop(Selector(s))
    loop.time = lambda: s.now
    time.time = lambda: s.now
    asyncio.set_event_loop(loop)
    transport_factory.get_transport_factories()[:] = [Factory(s)]

    def tool(*arguments):
        sys.argv = ["moteus_tool", "-t", "1", *arguments]
        loop.run_until_complete(moteus_tool.async_main())

    s.supply(24)
    if what == "info":
        tool("--info")
        return
    if what == "inductance":
        print(json.dumps(loop.run_until_complete(inductance())))
        return
    tool("--calibrate")
    (log,) = pathlib.Path().glob("moteus-cal-*.log")
    out = {"report": json.loads(log.read_text()), "seconds": s.now}
    s.supply(0)
    s.supply(24)
    for name in ("motor.poles", "motor.Kv", "motor.resistance_ohm"):
        out[name] = loop.run_until_complete(kept(name))
    out["turns"] = loop.run_until_complete(turns())
    print(json.dumps(out))


main()
