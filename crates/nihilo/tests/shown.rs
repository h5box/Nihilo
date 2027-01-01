//! A display is compared with a picture, and what was shown instead can be taken for the next one.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const SENTINEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = Dir(std::env::temp_dir().join(format!("nihilo-shown-{name}-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&dir.0);
        dir
    }

    fn write(&self, file: &str, text: impl AsRef<[u8]>) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The only run.
    fn sim(&self, scenario: &str) -> Value {
        let words = ["--json", "sim", scenario];
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("-C").arg(&self.0).args(words).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}{}", String::from_utf8_lossy(&out.stderr)));
        assert!(v["result"]["runs"].is_array(), "{v}");
        v["result"]["runs"][0].clone()
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
    }
}

/// A picture in red, green and blue, by its point.
fn picture(width: u32, height: u32, point: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width, height);
    e.set_color(png::ColorType::Rgb);
    let pixels: Vec<u8> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| point(x, y)).collect();
    e.write_header().unwrap().write_image_data(&pixels).unwrap();
    out
}

fn pixels(file: &Path) -> (u32, u32, Vec<u8>) {
    let mut r = png::Decoder::new(std::io::Cursor::new(std::fs::read(file).unwrap())).read_info().unwrap();
    let mut data = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut data).unwrap();
    (info.width, info.height, data)
}

/// Asks for a picture that nobody has drawn, then for what was there instead, then for that with a flaw.
fn asks(dir: &Dir, scenario: &str, seen: &str, differs: &str) {
    dir.write("wanted.png", picture(128, 64, |_, _| [0; 3]));
    let run = dir.sim(scenario);
    assert_eq!(run["passed"], false);
    let files: Vec<&str> = run["mistaken"][0]["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    assert_eq!(files, [seen, differs]);
    let (width, height, points) = pixels(&dir.0.join(seen));
    let lit = points.iter().filter(|v| **v > 0).count();
    assert_eq!((width, height, points.len()), (128, 64, 128 * 64));
    let said = run["checks"][0]["measured"].as_str().unwrap();
    assert!(lit > 100 && said.starts_with(&format!("{lit} points differ, all in ")), "{lit}: {said}");
    // All that is there is too much.
    let (width, height, blue) = pixels(&dir.0.join(differs));
    assert_eq!((width, height), (4 * 128, 4 * 64));
    assert_eq!(blue.as_chunks().0.iter().filter(|p| **p == [0, 96, 255]).count(), 16 * lit);

    std::fs::copy(dir.0.join(seen), dir.0.join("wanted.png")).unwrap();
    let run = dir.sim(scenario);
    assert_eq!((&run["passed"], run["checks"][0]["measured"].as_str()), (&true.into(), Some("no point differs")), "{run}");
    assert!(run["mistaken"].is_null());

    // What is in the file counts, and not its name: the same name, and one point less.
    let first = points.iter().position(|v| *v > 0).unwrap() as u32;
    dir.write("wanted.png", picture(128, 64, |x, y| if y * 128 + x == first { [0; 3] } else { [points[(y * 128 + x) as usize]; 3] }));
    let run = dir.sim(scenario);
    let (x, y) = (first % 128, first / 128);
    let said = format!("1 point differs, the one {x} from the left and {y} from the top");
    assert_eq!((&run["passed"], run["checks"][0]["measured"].as_str()), (&false.into(), Some(said.as_str())));
}

#[test]
fn a_display_shows_a_picture() {
    let dir = Dir::new("device");
    for part in ["hw", "fw"] {
        copy(&Path::new(SENTINEL).join(part), &dir.0.join(part));
    }
    std::fs::copy(Path::new(SENTINEL).join("nihilo.toml"), dir.0.join("nihilo.toml")).unwrap();
    let source = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    dir.write("hw/main.nhl", format!("{source}\nscenario looked-at for 2s {{ ambient 23C\nexpect oled shows \"wanted.png\"\n}}\n"));
    asks(&dir, "looked-at", "build/sim/looked-at/oled-1-seen.png", "build/sim/looked-at/oled-1-differs.png");
}

#[test]
fn so_does_one_of_a_machine() {
    let dir = Dir::new("machine");
    for part in ["hw", "fw"] {
        copy(&Path::new(SENTINEL).join(part), &dir.0.join("sentinel").join(part));
    }
    std::fs::copy(Path::new(SENTINEL).join("nihilo.toml"), dir.0.join("sentinel/nihilo.toml")).unwrap();
    dir.write("nihilo.toml", "[machine]\nname = \"one\"\n");
    let source =
        "use sentinel\nmachine One { left: Sentinel }\nscenario looked-at for 2s { ambient 23C\nexpect left/oled shows \"wanted.png\"\n}\n";
    dir.write("hw/main.nhl", source);
    asks(&dir, "looked-at", "build/sim/looked-at/left/oled-1-seen.png", "build/sim/looked-at/left/oled-1-differs.png");
}
