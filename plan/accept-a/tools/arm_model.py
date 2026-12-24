"""The arm in MuJoCo from the maker's own file (TheRobotStudio/SO-ARM100, Simulation/SO101/so101_new_calib.xml):
bodies and joints as published, without meshes, the published actuators and joint losses taken out."""
import pathlib, re, xml.etree.ElementTree as ET
import mujoco, numpy as np
HERE = pathlib.Path(__file__).resolve().parent.parent
JOINTS = ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]

def load(damping=0.0, friction=0.0, armature=0.0, limits=True, timestep=0.0005):
    root = ET.fromstring((HERE / "dl/so101/so101_new_calib.xml").read_text())
    for tag in ("asset", "actuator", "equality"):
        for e in root.findall(tag): root.remove(e)
    for d in root.findall("default"): root.remove(d)
    for b in root.iter("body"):
        b.attrib.pop("childclass", None)
        for g in list(b.findall("geom")): b.remove(g)
        for j in b.findall("joint"):
            j.attrib.pop("class", None)
            j.set("damping", str(damping)); j.set("frictionloss", str(friction)); j.set("armature", str(armature))
            if not limits: j.attrib.pop("range", None)
    comp = root.find("compiler"); comp.attrib.pop("meshdir", None); comp.set("balanceinertia", "false")
    opt = ET.SubElement(root, "option"); opt.set("timestep", str(timestep)); opt.set("integrator", "implicitfast")
    m = mujoco.MjModel.from_xml_string(ET.tostring(root, encoding="unicode"))
    assert [mujoco.mj_id2name(m, mujoco.mjtObj.mjOBJ_JOINT, i) for i in range(m.njnt)] == JOINTS
    return m

def gravity(m, deg):
    """Torque in Nm that the weight puts on each joint in this pose (positive turns the joint up its scale)."""
    d = mujoco.MjData(m); d.qpos[:] = np.radians(deg); mujoco.mj_forward(m, d)
    return -d.qfrc_bias.copy(), d

if __name__ == "__main__":
    m = load()
    print("moving mass", sum(m.body_mass[2:]), "kg; ranges", np.degrees(m.jnt_range).round(1).tolist())
    s = mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_SITE, "gripperframe")
    for p in ([0,-100,96.8,50,0,0],[0,0,0,0,0,0],[0,90,-90,0,0,0],[0,80,-80,0,0,0],[0,85,-90,5,0,0],[0,45,-45,0,0,0],[0,90,-96,0,0,0],[0,-90,90,0,0,0]):
        g, d = gravity(m, p)
        print(p, "gripper at", d.site_xpos[s].round(3), "gravity Nm", g.round(3))
    best = None
    rng = np.random.default_rng(1)
    for j, n in enumerate(JOINTS):
        w = (0, None)
        for _ in range(20000):
            p = np.degrees(rng.uniform(m.jnt_range[:,0], m.jnt_range[:,1])); p[0] = 0
            g, _ = gravity(m, p)
            if abs(g[j]) > abs(w[0]): w = (g[j], p.round(0).tolist())
        print("hardest for", n, round(w[0], 3), "Nm at", w[1])
