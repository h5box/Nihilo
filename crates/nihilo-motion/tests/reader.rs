//! What the reader of MJCF says about files it cannot take, and what it leaves out.

use nihilo_ir::Severity;
use nihilo_motion::*;

fn body(inside: &str) -> String {
    format!("<mujoco><worldbody>\n<body name=\"a\">{inside}</body>\n</worldbody></mujoco>")
}

const HINGE: &str = "<joint name=\"j\"/><geom size=\"0.1\"/>";

#[test]
fn says_what_is_wrong() {
    let after = |more: &str| body(HINGE).replace("</mujoco>", &format!("{more}</mujoco>"));
    let cases = [
        ("<robot name=\"a\"/>".into(), "B002", "not a description"),
        ("<mujoco".into(), "B001", "name"),
        (body("<joint/>"), "B005", "moves nothing that weighs"),
        (body("<joint type=\"ball\"/><geom size=\"0.1\"/>"), "B003", "ball joint"),
        (body("<joint axis=\"0 0 0\"/><geom size=\"0.1\"/>"), "B005", "no direction"),
        (body("<joint axis=\"0 0\"/><geom size=\"0.1\"/>"), "B002", "2 numbers, not 3"),
        (body("<joint axis=\"0 0 up\"/><geom size=\"0.1\"/>"), "B002", "not a list of numbers"),
        (body("<joint range=\"10 -10\"/><geom size=\"0.1\"/>"), "B005", "lower end"),
        (body("<joint limited=\"true\"/><geom size=\"0.1\"/>"), "B002", "no `range`"),
        (body("<joint damping=\"-1\"/><geom size=\"0.1\"/>"), "B005", "negative friction"),
        (body("<joint/><geom type=\"box\" size=\"0.1 0.1\"/>"), "B002", "3 sizes"),
        (body("<joint/><geom type=\"mesh\" mesh=\"m\"/>"), "B002", "mass of this shape is not known"),
        (body("<joint/><geom size=\"0.1\" quat=\"0 0 0 0\"/>"), "B002", "no direction"),
        (body("<joint/><geom size=\"0.1\" quat=\"1 0 0 0\" euler=\"0 0 0\"/>"), "B002", "twice"),
        (body("<joint/><geom size=\"0.1\" class=\"b\"/>"), "B002", "no class `b`"),
        (body("<inertial mass=\"1\" diaginertia=\"1 1 3\"/>"), "B005", "nothing can have"),
        (body("<inertial diaginertia=\"1 1 1\"/>"), "B002", "`mass` is missing"),
        (body("<inertial mass=\"1\"/>"), "B002", "moments of inertia are missing"),
        (body("<body name=\"a\"/>"), "B005", "exists twice"),
        (body("<body name=\"b\"><freejoint/><geom size=\"1\"/></body>"), "B005", "free but hangs"),
        (body("<body name=\"b\" gravcomp=\"1\"/>"), "B003", "gravcomp"),
        (body("<composite/>"), "B003", "composite"),
        (body("<leg/>"), "B002", "nobody knows"),
        (after("<equality><weld body1=\"a\"/></equality>"), "B003", "<weld>"),
        (after("<tendon><fixed stiffness=\"3\"/></tendon>"), "B003", "tendon that pulls"),
        (after("<include file=\"b.xml\"/>"), "B003", "include"),
        (after("<actuator><motor joint=\"k\"/></actuator>"), "B002", "no joint `k`"),
        (after("<actuator><motor tendon=\"k\"/></actuator>"), "B003", "does not drive a joint"),
        (after("<actuator><muscle joint=\"j\"/></actuator>"), "B003", "<muscle>"),
        (after("<actuator><motor joint=\"j\" gear=\"0\"/></actuator>"), "B005", "nobody can build"),
        (after("<actuator><position joint=\"j\"/><motor joint=\"j\"/></actuator>"), "B003", "second actuator"),
        (after("<compiler settotalmass=\"3\"/>"), "B003", "settotalmass"),
    ];
    for (xml, code, why) in cases {
        let (read, said) = mjcf::read("robot.xml", &xml);
        assert!(read.is_none(), "{xml}");
        let hit = said.0.iter().find(|d| d.code == code && d.message.contains(why));
        let hit = hit.unwrap_or_else(|| panic!("{code} {why} for {xml}: {said:#?}"));
        assert!(code == "B005" || hit.span.is_some(), "{hit:?}");
        assert!(code == "B001" || hit.help.is_some(), "{hit:?}");
    }
    let many = body(&(0..70).map(|i| format!("<body name=\"b{i}\"/>")).collect::<String>());
    assert!(mjcf::read("robot.xml", &many).1.0[0].message.contains("more than the 64"));
}

#[test]
fn says_what_it_leaves_out() {
    let xml = body(HINGE).replace("</mujoco>", "<option density=\"1.2\"/><actuator><velocity joint=\"j\" kv=\"3\"/></actuator></mujoco>");
    let (read, said) = mjcf::read("robot.xml", &xml);
    assert!(read.is_some());
    let found: Vec<_> = said.0.iter().map(|d| (d.code.as_str(), d.severity)).collect();
    assert_eq!(found, [("B004", Severity::Warning); 2], "{said:#?}");
}

#[test]
fn the_so101_as_data() {
    let (b, said) = mjcf::read("so101.xml", SO101);
    let b = b.unwrap();
    assert!(said.0.is_empty(), "{said:#?}");
    let names: Vec<&str> = b.axes().map(|(_, a)| a.name.as_str()).collect();
    assert_eq!(names, ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]);
    let a = &b.links[b.joint("elbow_flex").unwrap()].joint.axis().unwrap();
    assert_eq!((a.range, a.damping, a.friction), (Some((-1.69, 1.69)), 0.6, 0.052));
    let m = a.motor.as_ref().unwrap();
    assert_eq!((m.rotor, m.torque, m.servo), (0.028, Some(2.94), Some(Servo { kp: 998.22, kd: 2.731 })));
    assert!(b.frames.iter().any(|f| f.name == "gripperframe"));
    let kg: f64 = b.links.iter().map(|l| l.mass.kg).sum();
    assert!((kg - 0.64545).abs() < 1e-9, "{kg}");
    let again: Bodies = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    assert_eq!(again, b);
}

#[test]
fn says_what_is_wrong_with_urdf() {
    let robot = |inside: &str| format!("<robot name=\"r\">{inside}</robot>");
    let heavy = "<inertial><mass value=\"1\"/><inertia ixx=\"1\" iyy=\"1\" izz=\"1\" ixy=\"0\" ixz=\"0\" iyz=\"0\"/></inertial>";
    let two = |joint: &str| robot(&format!("<link name=\"a\"/><link name=\"b\">{heavy}</link>{joint}"));
    let joint =
        |kind: &str, more: &str| two(&format!("<joint name=\"j\" type=\"{kind}\"><parent link=\"a\"/><child link=\"b\"/>{more}</joint>"));
    assert!(urdf::read("r.urdf", &joint("continuous", "")).0.is_some());
    let cases = [
        ("<mujoco/>".into(), "B002", "not a robot in URDF"),
        (robot("<link/>"), "B002", "no `name`"),
        (robot("<link name=\"a\"/><link name=\"a\"/>"), "B002", "exists twice"),
        (joint("revolute", ""), "B002", "`<limit>` is missing"),
        (joint("round", ""), "B002", "no joint `round`"),
        (joint("planar", ""), "B003", "planar"),
        (joint("continuous", "<mimic joint=\"k\"/>"), "B003", "follows another"),
        (joint("continuous", "<axis xyz=\"0 0 0\"/>"), "B005", "no direction"),
        (two("<joint name=\"j\" type=\"fixed\"><parent link=\"a\"/><child link=\"c\"/></joint>"), "B002", "no link `c`"),
        (
            two(
                "<joint name=\"j\" type=\"fixed\"><parent link=\"a\"/><child link=\"b\"/></joint><joint name=\"k\" type=\"fixed\"><parent link=\"b\"/><child link=\"a\"/></joint>",
            ),
            "B003",
            "ring",
        ),
        (
            two(
                "<joint name=\"j\" type=\"fixed\"><parent link=\"a\"/><child link=\"b\"/></joint><joint name=\"k\" type=\"fixed\"><parent link=\"a\"/><child link=\"b\"/></joint>",
            ),
            "B003",
            "second joint",
        ),
        (robot("<link name=\"a\"><inertial><mass value=\"1\"/></inertial></link>"), "B002", "`<inertia>` is missing"),
        (robot("<link name=\"a\"><inertial><mass/></inertial></link>"), "B002", "`value` is missing"),
    ];
    for (xml, code, why) in cases {
        let (read, said) = urdf::read("r.urdf", &xml);
        assert!(read.is_none(), "{xml}");
        let hit = said.0.iter().find(|d| d.code == code && d.message.contains(why));
        assert!(hit.is_some_and(|d| d.help.is_some()), "{code} {why} for {xml}: {said:#?}");
    }
}

/// What a format has no word for is said, not dropped.
#[test]
fn says_what_a_file_cannot_hold() {
    let mut b = mjcf::read("so101.xml", SO101).0.unwrap();
    let elbow = b.joint("elbow_flex").unwrap();
    let a = b.links[elbow].joint.axis_mut().unwrap();
    a.motor.as_mut().unwrap().efficiency = 0.8;
    let (_, said) = mjcf::write(&b);
    assert!(said.0.len() == 1 && said.0[0].code == "B004" && said.0[0].message.contains("losses"), "{said:?}");
    b.links[elbow].joint.axis_mut().unwrap().motor.as_mut().unwrap().lasting = Some(1.0);
    let (_, said) = mjcf::write(&b);
    assert!(said.0.len() == 2 && said.0[0].message.contains("for good"), "{said:?}");
    let (_, said) = urdf::write(&b);
    // The elbow has lost more than the other five, which are named together.
    assert_eq!(said.0.len(), 2, "{said:?}");
    assert!(said.0.iter().any(|d| d.message.contains("`elbow_flex`: ") && d.message.contains("rotor, the losses of its gear, its servo")));
    let five = said.0.iter().find(|d| !d.message.contains("losses")).unwrap();
    assert_eq!(five.subject.len(), 5, "{five:?}");
    assert!(five.subject.iter().all(|j| five.message.contains(&format!("`{j}`"))), "{five:?}");
    b.links.iter_mut().filter_map(|l| l.joint.axis_mut()?.motor.as_mut()).for_each(|m| m.efficiency = 0.8);
    let (_, said) = mjcf::write(&b);
    let losses: Vec<_> = said.0.iter().filter(|d| d.message.contains("losses")).collect();
    assert!(losses.len() == 1 && losses[0].subject.len() == 6, "{said:?}");
    let mut b = mjcf::read("so101.xml", SO101).0.unwrap();
    b.pad(Some(1), Rubber { friction: 0.5, stiffness: 1e4, damping: 10.0 });
    let (_, said) = mjcf::write(&b);
    assert!(said.0.len() == 1 && said.0[0].code == "B004" && said.0[0].message.contains("pads"), "{said:?}");
    assert!(urdf::write(&b).1.0.iter().any(|d| d.message.contains("pads")));
}
