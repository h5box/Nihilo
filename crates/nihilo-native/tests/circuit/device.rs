//! A circuit compiled together with the driver in `driver.c`, and what one run of
//! it said.

use super::bench::Bench;
use nihilo_ir::{Design, NetId, PartId, PinRef};
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::number::{Numbers, all_values};
use nihilo_native::{HEADERS, circuit};
use std::fmt::Write;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// No run takes longer, however busy the machine is: the driver limits the time of the
/// processor itself.
const PATIENCE: Duration = Duration::from_secs(600);

pub struct Device {
    pub numbers: Numbers,
    pub design: Design,
    program: PathBuf,
}

/// Seconds as picoseconds.
pub fn ps(seconds: f64) -> u64 {
    (seconds * 1e12).round() as u64
}

fn c_numbers(values: &[f64]) -> String {
    let list: Vec<String> = values.iter().map(|v| format!("{v:?}")).collect();
    if list.is_empty() { "0".into() } else { list.join(", ") }
}

impl Device {
    pub fn of(bench: &Bench) -> Device {
        Device::build(&bench.design, 25.0, HOST_FLAGS, &[])
    }
    pub fn at(bench: &Bench, celsius: f64) -> Device {
        Device::build(&bench.design, celsius, HOST_FLAGS, &[])
    }
    pub fn build(design: &Design, celsius: f64, flags: &[&str], link: &[&str]) -> Device {
        let numbers = Numbers::of(design);
        let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("circuit")).unwrap();
        let source = circuit::source(design).unwrap();
        let mut values = String::new();
        let _ = writeln!(
            values,
            "extern const double driver_params[];\nconst double driver_params[] = {{{}}};",
            c_numbers(&all_values(design))
        );
        let counts = [
            ("nets", numbers.net_count()),
            ("pins", numbers.pin_count()),
            ("parts", design.parts.len()),
            ("param_count", numbers.param_count()),
        ];
        for (name, n) in counts {
            let _ = writeln!(values, "extern const int driver_{name};\nconst int driver_{name} = {n};");
        }
        let _ = writeln!(values, "extern const double driver_ambient;\nconst double driver_ambient = {celsius:?};");
        let fixed: Vec<(&str, &str)> =
            HEADERS.iter().chain(circuit::FILES).copied().chain([("driver.c", include_str!("driver.c"))]).collect();
        let common = cc.directory(fixed.iter().copied()).unwrap();
        let own = cc.directory([("design.c", source.as_str()), ("values.c", values.as_str())]).unwrap();
        let include = format!("-I{}", common.display());
        let flags: Vec<String> = flags.iter().map(|f| f.to_string()).chain([include]).collect();
        let files =
            [common.join("circuit.c"), common.join("nh_math.c"), common.join("driver.c"), own.join("design.c"), own.join("values.c")];
        let units: Vec<(PathBuf, Vec<String>)> = files.into_iter().map(|f| (f, flags.clone())).collect();
        let objects = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{:#?}", d.0));
        for o in &objects {
            assert!(o.warnings.0.is_empty(), "{:#?}", o.warnings.0);
        }
        let objects: Vec<PathBuf> = objects.into_iter().map(|o| o.path).collect();
        let link: Vec<&str> = link.iter().copied().chain(["-lm"]).collect();
        let program = cc.link(&objects, &link, "exe").unwrap();
        // To look at by hand.
        std::fs::write(program.with_extension("c"), source + &values).unwrap();
        Device { numbers, design: design.clone(), program }
    }

    /// The program; beside it lie its tables and its last script.
    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn pin(&self, path: &str) -> usize {
        let (part, pin) = path.rsplit_once('.').unwrap();
        let part = self.part(part);
        self.numbers.pin(PinRef { part, pin: self.design.def(part).pin(pin).unwrap_or_else(|| panic!("no pin {path}")) })
    }
    pub fn part(&self, path: &str) -> PartId {
        self.design.part_by_path(path).unwrap_or_else(|| panic!("no part {path}"))
    }
    /// By its name, or that of a pin on it.
    pub fn net(&self, name: &str) -> NetId {
        self.design.net_by_name(name).unwrap_or_else(|| {
            let (part, pin) = name.rsplit_once('.').unwrap_or_else(|| panic!("no net {name}"));
            let part = self.part(part);
            self.numbers.net(PinRef { part, pin: self.design.def(part).pin(pin).unwrap() })
        })
    }
    /// `part.element.param`
    pub fn param(&self, path: &str) -> usize {
        let (rest, param) = path.rsplit_once('.').unwrap();
        let (part, element) = rest.rsplit_once('.').unwrap();
        self.numbers.param(&self.design, self.part(part), element, param).unwrap_or_else(|| panic!("no parameter {path}"))
    }

    /// Runs a script with these arguments of the driver. The script stays beside the
    /// program, to run it again by hand.
    pub fn run(&self, script: &str, arguments: &[&str]) -> Run {
        self.try_run(script, arguments).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The error tells how the program died, or that it did not end.
    pub fn try_run(&self, script: &str, arguments: &[&str]) -> Result<Run, String> {
        // Another test program may run the same circuit at the same time.
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let run = format!("{}-{}", std::process::id(), RUNS.fetch_add(1, Ordering::Relaxed));
        let [input, output] = ["script", "output"].map(|kind| self.program.with_extension(format!("{run}.{kind}")));
        std::fs::write(&input, script).unwrap();
        let mut child = Command::new(&self.program)
            .args(arguments)
            .stdin(File::open(&input).unwrap())
            .stdout(File::create(&output).unwrap())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if started.elapsed() > PATIENCE {
                child.kill().unwrap();
                child.wait().unwrap();
                return Err(format!("no end after {PATIENCE:?}: {} {arguments:?} < {}", self.program.display(), input.display()));
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        if !status.success() {
            return Err(format!("{status:?}: {} {arguments:?} < {}", self.program.display(), input.display()));
        }
        let lines = std::fs::read_to_string(&output).unwrap().lines().map(str::to_string).collect();
        // Those of a run that failed stay for whoever repeats it.
        [input, output].iter().for_each(|file| std::fs::remove_file(file).unwrap());
        Ok(Run { lines })
    }
}

/// What the driver printed.
pub struct Run {
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub at: u64,
    pub power: bool,
    pub index: usize,
    pub high: bool,
}

impl Run {
    fn starting<'r>(&'r self, word: &'r str) -> impl Iterator<Item = Vec<&'r str>> + 'r {
        self.lines.iter().map(|l| l.split(' ').collect::<Vec<_>>()).filter(move |l| l[0] == word)
    }
    pub fn error(&self) -> Option<&str> {
        self.lines.iter().find_map(|l| l.strip_prefix("error "))
    }
    pub fn bytes(&self) -> &str {
        self.lines.iter().find_map(|l| l.strip_prefix("bytes ")).unwrap()
    }
    pub fn events(&self) -> Vec<Event> {
        self.starting("event")
            .map(|l| Event { at: l[1].parse().unwrap(), power: l[2] == "power", index: l[3].parse().unwrap(), high: l[4] == "1" })
            .collect()
    }
    /// Answers to `volts`: time and one value for each net asked for.
    pub fn volts(&self) -> Vec<(u64, Vec<f64>)> {
        self.starting("volts").map(|l| (l[1].parse().unwrap(), l[2..].iter().map(|v| v.parse().unwrap()).collect())).collect()
    }
    pub fn traces(&self, net: usize) -> Vec<(u64, f64)> {
        self.starting("trace").filter(|l| l[1].parse() == Ok(net)).map(|l| (l[2].parse().unwrap(), l[3].parse().unwrap())).collect()
    }
    /// Numbers behind `word <index>` in the last answer.
    pub fn numbers(&self, word: &str, index: usize) -> Vec<f64> {
        let found = self.starting(word).filter(|l| l[1].parse() == Ok(index)).last().unwrap_or_else(|| panic!("no {word} {index}"));
        found[2..].iter().map(|v| v.parse().unwrap()).collect()
    }
    /// Numbers behind `word <time> <index>`, one row for each time.
    pub fn answers(&self, word: &str, index: usize) -> Vec<(u64, Vec<f64>)> {
        let mine = self.starting(word).filter(|l| l[2].parse() == Ok(index));
        mine.map(|l| (l[1].parse().unwrap(), l[3..].iter().map(|v| v.parse().unwrap()).collect())).collect()
    }
    pub fn net(&self, index: usize) -> NetStats {
        let n = self.numbers("net", index);
        NetStats {
            min: n[0],
            max: n[1],
            volt_seconds: n[2],
            last: n[3],
            settled_at: n[4],
            settled_min: n[5],
            settled_max: n[6],
            lowest_high: n[7],
            highest_low: n[8],
            rise: n[9],
            fall: n[10],
            rises: n[11],
            falls: n[12],
            swings: n[13],
        }
    }
    pub fn pin(&self, index: usize) -> PinStats {
        let n = self.numbers("pin", index);
        PinStats {
            min: n[0],
            max: n[1],
            over_supply: n[2],
            drive_amps: n[3],
            clamp_amps: n[4],
            clamp_sustained_amps: n[5],
            clamp_coulombs: n[6],
            doubtful: n[7],
        }
    }
    pub fn part(&self, index: usize) -> PartStats {
        let n = self.numbers("part", index);
        PartStats {
            coulombs: n[0],
            peak_amps: n[1],
            peak_volts: n[2],
            joules: n[3],
            peak_watts: n[4],
            together: Together { times: n[5], with: n[6], seconds: n[7], amps: n[8], joules: n[9] },
        }
    }
    /// Coulombs, peak amperes, joules, and the seconds at which the peak was.
    pub fn supply(&self) -> [f64; 4] {
        let l = self.starting("supply").last().unwrap();
        [1, 2, 3, 4].map(|i| l[i].parse().unwrap())
    }
    pub fn time(&self) -> Time {
        let l = self.starting("time").last().unwrap();
        let [seconds, rounds, events, solves, work] = [1, 2, 3, 4, 5].map(|i| l[i].parse().unwrap());
        Time { seconds, rounds, events, solves, work }
    }
}

/// What a run took: seconds of one core, rounds of the loop of the scheduler, events
/// it was told, calls of a solver, and work as the circuit counts it.
#[derive(Clone, Copy, Debug)]
pub struct Time {
    pub seconds: f64,
    pub rounds: f64,
    pub events: f64,
    pub solves: f64,
    pub work: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct NetStats {
    pub min: f64,
    pub max: f64,
    pub volt_seconds: f64,
    pub last: f64,
    pub settled_at: f64,
    pub settled_min: f64,
    pub settled_max: f64,
    pub lowest_high: f64,
    pub highest_low: f64,
    pub rise: f64,
    pub fall: f64,
    pub rises: f64,
    pub falls: f64,
    pub swings: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct PinStats {
    pub min: f64,
    pub max: f64,
    pub over_supply: f64,
    pub drive_amps: f64,
    pub clamp_amps: f64,
    pub clamp_sustained_amps: f64,
    pub clamp_coulombs: f64,
    pub doubtful: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct PartStats {
    pub coulombs: f64,
    pub peak_amps: f64,
    pub peak_volts: f64,
    pub joules: f64,
    pub peak_watts: f64,
    pub together: Together,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Together {
    pub times: f64,
    pub with: f64,
    pub seconds: f64,
    pub amps: f64,
    pub joules: f64,
}
