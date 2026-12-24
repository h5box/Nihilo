"""The maker's arm (so101_new_calib.xml) on the published servo with the publisher's own MuJoCo coupling: bam.mujoco.MujocoController of
better-actuator-models 1.2.0, the package LeRobot's environment holds, motor feetech_sts3215_12V, friction model m1..m6. P = 16 and
acceleration 254 as LeRobot sets them, 12 V. Nothing of the board's simulation goes in but the goals and the start."""
import sys, pathlib; HERE = pathlib.Path(__file__).resolve().parent; sys.path.insert(0, str(HERE)); sys.path.append(str(HERE.parent / "dl/bam"))
import numpy as np, mujoco, xml.etree.ElementTree as ET
from arm_model import JOINTS
from bam.model import load_model; from bam.mujoco import MujocoController
def load(timestep):
    root = ET.fromstring((HERE.parent / "dl/so101/so101_new_calib.xml").read_text())
    for tag in ("asset", "actuator", "equality"):
        for e in root.findall(tag): root.remove(e)
    for d in root.findall("default"): root.remove(d)
    for b in root.iter("body"):
        b.attrib.pop("childclass", None)
        for g in list(b.findall("geom")): b.remove(g)
        for j in b.findall("joint"):
            j.attrib.pop("class", None); j.set("damping", "0.01"); j.set("frictionloss", "0.01"); j.set("armature", "0.01")
            j.set("solreffriction", f"{2 * timestep} 1"); j.set("solimpfriction", "0.999 0.9999 0.0001 0.5 2")
    c = root.find("compiler"); c.attrib.pop("meshdir", None); c.set("balanceinertia", "false")
    o = ET.SubElement(root, "option"); o.set("timestep", str(timestep)); o.set("integrator", "implicitfast")
    a = ET.SubElement(root, "actuator")
    for j in JOINTS: ET.SubElement(a, "motor", name=j, joint=j)
    return mujoco.MjModel.from_xml_string(ET.tostring(root, encoding="unicode"))
class Arm:
    def __init__(self, start_deg, model="m6", P=16, volts=12.0, dt=0.0005, torque=True):
        self.dt = dt; self.m = load(dt); self.d = mujoco.MjData(self.m); self.d.qpos[:] = np.radians(start_deg)
        s = load_model(motor_name="feetech_sts3215_12V", model=model); a = s.actuator; a.vin, a.kp = volts, P; a.profile_acceleration = a.register_acceleration(254, 254)
        self.c = MujocoController(s, JOINTS, self.m, self.d); self.c.torque_enable = torque; self.servo = s
    def step(self, goal_deg):
        self.c.q_target[:] = np.radians(goal_deg); self.c.update(); mujoco.mj_step(self.m, self.d)
    @property
    def deg(self): return np.degrees(self.d.qpos)
if __name__ == "__main__":
    for m in "m1 m2 m3 m4 m5 m6".split():
        s = load_model(motor_name="feetech_sts3215_12V", model=m); a = s.actuator; k = s.kt.value / s.R.value * 12 * 16 * a.error_gain * s.error_gain_ratio.value
        print(m, f"holding stiffness P 16, 12 V: {k:.2f} Nm/rad = {k * np.pi / 180:.3f} Nm/deg")
