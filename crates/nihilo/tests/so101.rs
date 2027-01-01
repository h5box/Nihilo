//! LeRobot as it comes from its own package leads the arm of `examples/so101`, sees through its camera and takes a block to a tray.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Runs(Child);
impl Drop for Runs {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap()) {
        let (at, name) = (e.path(), e.file_name());
        if name == "build" {
            continue;
        }
        if at.is_dir() { copy(&at, &to.join(name)) } else { std::fs::copy(&at, to.join(name)).map(|_| ()).unwrap() }
    }
}

/// Waits for a line that has this in it.
fn hears(from: &mut impl BufRead, what: &str) -> String {
    let (mut all, begun) = (String::new(), Instant::now());
    while begun.elapsed() < Duration::from_secs(300) {
        let mut line = String::new();
        assert!(from.read_line(&mut line).unwrap() > 0, "it ended before it said `{what}`:\n{all}");
        if line.contains(what) {
            return line;
        }
        all += &line;
    }
    panic!("nobody said `{what}`:\n{all}");
}

#[test]
fn lerobot_takes_the_block_that_it_sees() {
    let python = std::env::var("NIHILO_LEROBOT").unwrap_or("python3".into());
    let there = Command::new(&python).args(["-c", "import lerobot.motors, zmq, cv2, websockets, gymnasium"]).output();
    if !there.is_ok_and(|o| o.status.success()) {
        println!("skipped: no Python with lerobot, pyzmq and websockets (set NIHILO_LEROBOT, see tools/lerobot.txt)");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("so101-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for of in ["arm-driver", "fetch/eye", "so101"] {
        copy(&root().join("examples").join(of), &dir.join(of));
    }
    let at = dir.join("so101");
    let mut dev = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    dev.current_dir(&at).env("NIHILO_REGISTRY", root().join("registry")).args(["--json", "dev", "--ports"]);
    let mut dev = Runs(dev.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap());
    let mut said = BufReader::new(dev.0.stdout.take().unwrap());
    hears(&mut said, "\"told\":\"page\"");
    let _drains = std::thread::spawn(move || std::io::copy(&mut said, &mut std::io::sink()));

    let port = (20000 + std::process::id() % 20000).to_string();
    let run = |program: &str, arguments: &[&str]| {
        let mut c = Command::new(&python);
        c.current_dir(&at).env("PYTHONPATH", root().join("python")).env("PYTHONUNBUFFERED", "1").arg(program).args(arguments);
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        Runs(c.spawn().unwrap())
    };
    let mut eyes = run("eyes.py", &[&port]);
    hears(&mut BufReader::new(eyes.0.stdout.take().unwrap()), "pictures at");
    let mut brain = run("take.py", &["build/live/driver/pc", &port]);
    // LeRobot asks whether to use the file with the calibration.
    brain.0.stdin.take().unwrap().write_all(b"\n").unwrap();
    let (mut out, mut wrong) = (String::new(), String::new());
    use std::io::Read;
    brain.0.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    brain.0.stderr.take().unwrap().read_to_string(&mut wrong).unwrap();
    println!("{out}");
    assert!(brain.0.wait().unwrap().success() && out.contains("holds it"), "{out}\n{wrong}");

    // Where the two blocks are, by the simulation itself.
    let look = "import json, sys\nfrom nihilo_gym import Live\nwith Live(sys.argv[1]) as l:\n    now = l.step(0)\n    print(json.dumps({k: [1000 * v for v in now['things'][k]['at']] for k in ('block', 'other')} | {'on': [t['of'] for t in now['touching'] if 'block' in t['of']]}))";
    let found = Command::new(&python).env("PYTHONPATH", root().join("python")).args(["-c", look]).arg(&at).output().unwrap();
    let found: serde_json::Value =
        serde_json::from_slice(&found.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&found.stderr)));
    let place = |what: &str| [0, 1, 2].map(|k| found[what][k].as_f64().unwrap());
    let ([x, y, z], [u, v, _]) = (place("block"), place("other"));
    println!("the block lies at {x:.0} {y:.0} {z:.0} mm");
    assert!((x - 190.0).hypot(y + 170.0) < 5.0 && (z - 4.0).abs() < 0.5, "the block does not stand in the tray: {found}");
    assert_eq!(found["on"], serde_json::json!([["tray", "block"]]), "something else holds it: {found}");
    assert!((u - 200.0).hypot(v - 130.0) < 2.0, "the red one has moved: {found}");
    drop((eyes, dev));
    std::fs::remove_dir_all(&dir).unwrap();
}
