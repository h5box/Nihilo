//! The arm SO-101 twice, each time with the board of `examples/arm-driver`, its firmware and six servos:
//! as the part `world/so101` on their shafts, and as a machine whose links are said in its source.

use nihilo_ir::Fidelity;
use nihilo_lang::{Found, Project, compile_machine};
use nihilo_motion::{Bodies, Joint, SO101, mjcf};
use nihilo_native::{RunOptions, Session, SessionOptions, Stand, run_scenario};
use std::fmt::Write as _;
use std::path::Path;

const JOINTS: [&str; 6] = ["pan", "lift", "elbow", "wrist", "roll", "gripper"];
/// Where it lies at the start, as in the example.
const START: [f64; 6] = [0.0, -100.0, 96.8, 50.0, 0.0, 0.0];

/// The links and joints as somebody would write them.
fn source(b: &Bodies) -> String {
    let mut s = "use driver\nmachine Arm {\n".to_string();
    let mut names = JOINTS.iter();
    for l in &b.links {
        let ([x, y, z], i) = (l.mass.centre.map(|x| x * 1e3), l.mass.inertia.map(|x| format!("{x:.15}kgm2")).join(" "));
        writeln!(s, "    link {} {{ mass {:.9}g; centre {x:.9}mm {y:.9}mm {z:.9}mm; inertia {i} }}", l.name, l.mass.kg * 1e3).unwrap();
        let Some(parent) = l.parent.map(|p| &b.links[p].name) else { continue };
        let (m, [x, y, z]) = (l.pose.turn.matrix(), l.pose.at.map(|x| x * 1e3));
        // Three turns, one after the other about axes that stand still. Where the second is 90 degrees,
        // the first and the third do the same.
        let upright = m[2][0].abs() > 1.0 - 1e-12;
        let turns = [
            if upright { 0.0 } else { m[2][1].atan2(m[2][2]) },
            (-m[2][0]).clamp(-1.0, 1.0).asin(),
            if upright { (-m[0][1]).atan2(m[1][1]) } else { m[1][0].atan2(m[0][0]) },
        ];
        let [a, b, c] = turns.map(f64::to_degrees);
        let place = format!("at {x:.9}mm {y:.9}mm {z:.9}mm turn x {a:.9}deg turn y {b:.9}deg turn z {c:.9}deg");
        if let Joint::Hinge(axis) = &l.joint {
            let name = names.next().unwrap();
            assert_eq!(axis.along, [0.0, 0.0, 1.0]);
            let (low, high) = axis.range.unwrap();
            let range = format!("{:.9}deg..{:.9}deg", low.to_degrees(), high.to_degrees());
            writeln!(s, "    joint {name} from {parent} to {} {{", l.name).unwrap();
            writeln!(s, "        hinge z; {place}; range {range}; drive driver/{name}.OUT ratio 1; safe coast\n    }}").unwrap();
        } else {
            writeln!(s, "    joint its_{} from {parent} to {} {{ fixed; {place} }}", l.name, l.name).unwrap();
        }
    }
    s += "    driver: ArmDriver { on base at 0mm 0mm 0mm; without arm }\n}\nscenario path for 5s {\n";
    for (name, angle) in JOINTS.iter().zip(START) {
        writeln!(s, "    pose {name} {angle}deg").unwrap();
    }
    s + "    at 0s set driver/supply.volts 12V\n    at 1s set driver/pc.go 1\n}\n"
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().map(Result::unwrap).filter(|f| f.file_name() != "build") {
        let to = to.join(f.file_name());
        if f.file_type().unwrap().is_dir() {
            copy(&f.path(), &to);
        } else {
            std::fs::write(to, std::fs::read(f.path()).unwrap()).unwrap();
        }
    }
}

/// In the part the joints feel each other a millisecond late, in the machine within half a millisecond, and
/// everything between a servo and its link is other code. For the arm it is all the same, and none of
/// its joints, two of which lie on their stops, leaves them by itself.
#[test]
fn as_a_part_and_as_a_machine_it_moves_the_same() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm-driver");
    let device = Project::load(&example).unwrap();
    let c = nihilo_lang::compile(&device);
    let design = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags));
    let path = design.scenarios.iter().find(|s| s.name == "path").unwrap();
    let image = nihilo_native::build(&device, &design).unwrap_or_else(|e| panic!("{e:#?}"));
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };
    let mut session = Session::start(&image, &design, &options).unwrap();
    let report = run_scenario(&mut session, &design, path, &RunOptions::default()).unwrap();
    let part: Vec<Vec<f64>> = report.nodes[0].consoles["arm"].lines().map(|l| l.split(' ').map(|n| n.parse().unwrap()).collect()).collect();

    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("arm-machine");
    copy(&example, &root.join("driver"));
    std::fs::create_dir_all(root.join("hw")).unwrap();
    std::fs::write(root.join("nihilo.toml"), "[machine]\nname = \"arm\"\n").unwrap();
    std::fs::write(root.join("hw/main.nhl"), source(&mjcf::read("so101.xml", SO101).0.unwrap())).unwrap();
    // The encoder of a servo in a machine sees where its joint is, so nobody has to tell it.
    let main = root.join("driver/hw/main.nhl");
    let mut text = std::fs::read_to_string(&main).unwrap();
    for (id, angle) in [(2, "-100"), (3, "96.8"), (4, "50")] {
        assert!(text.contains(&format!("(id: {id}, angle: {angle})")));
        text = text.replace(&format!("(id: {id}, angle: {angle})"), &format!("(id: {id})"));
    }
    std::fs::write(&main, text).unwrap();
    let Ok(Found::Machine(project)) = Found::load(&root) else { panic!("no machine") };
    let c = compile_machine(&project);
    let machine = c.machine.clone().unwrap_or_else(|| panic!("{:#?}", c.diags));
    let devices: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
    let stand = Stand::build(&machine, &project.root, &devices).unwrap_or_else(|e| panic!("{e:#?}"));
    let played = stand.play(&mut stand.start(Fidelity::Fast).unwrap(), &machine.scenarios[0], &RunOptions::default()).unwrap();

    assert!(part.len() > 400, "{}", part.len());
    let highest = part.iter().map(|p| p[2]).fold(f64::MIN, f64::max);
    assert!(highest > -40.0, "it does not move: {highest}");
    for (j, name) in (0..6).zip(JOINTS) {
        let angle = &played.motion.links[stand.moving.joints[machine.joints.iter().position(|x| x.name == name).unwrap()]].angle;
        let off = part.iter().map(|p| (played.motion.read_at(angle, p[0]).to_degrees() - p[1 + j]).abs());
        let worst = off.fold(0.0, f64::max);
        println!("{name}: {worst:.3} degrees apart");
        assert!(worst < 0.1, "{name}: {worst} degrees");
    }
}
