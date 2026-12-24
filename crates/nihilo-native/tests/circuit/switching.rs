//! ngspice with bridges that switch and motors that turn, written by hand: nothing here is taken
//! from the solver. The switches are its own, the diodes too, and what a motor induces is a
//! source that follows a formula.

use std::fmt::Write;
use std::path::Path;
use std::process::Command;

/// Makes the thermal voltage 25.69 mV.
const CELSIUS: f64 = 24.97;
const VT: f64 = 25.69e-3;
/// In which a gate of the referee goes from 0 to 1.
const EDGE: f64 = 0.2e-9;

/// `duty` holds for one period each, the last one for ever.
pub struct Leg<'a> {
    pub name: &'a str,
    pub high: &'a str,
    pub mid: &'a str,
    pub duty: &'a [f64],
    pub hertz: f64,
    pub ohms: [f64; 2],
    pub vf: f64,
    pub dead: f64,
}

pub struct Deck {
    text: String,
    measures: Vec<String>,
}

impl Deck {
    pub fn new() -> Deck {
        Deck { text: format!("* bridges and motors\n.options temp={CELSIUS} tnom={CELSIUS} reltol=1e-4\n"), measures: Vec::new() }
    }
    pub fn line(&mut self, text: &str) -> &mut Deck {
        self.text += text;
        self.text.push('\n');
        self
    }
    /// The high side is closed in the middle of each period. Whoever closes waits for `dead`.
    /// Its currents are those of `Vh<name>` out of the supply, `Vl<name>` out of ground and
    /// `Vm<name>` out of the middle.
    pub fn leg(&mut self, l: &Leg, until: f64) -> &mut Deck {
        let period = 1.0 / l.hertz;
        let (mut high, mut low) = (vec![(0.0, 0.0)], vec![(0.0, 1.0)]);
        for n in 0..(until * l.hertz).ceil() as usize {
            let duty = l.duty[n.min(l.duty.len() - 1)];
            let (start, off) = (n as f64 * period, (1.0 - duty) / 2.0 * period);
            let go = |gate: &mut Vec<(f64, f64)>, at: f64, to: f64| gate.extend([(at - EDGE / 2.0, 1.0 - to), (at + EDGE / 2.0, to)]);
            go(&mut low, start + off, 0.0);
            go(&mut high, start + off + l.dead, 1.0);
            go(&mut high, start + period - off, 0.0);
            go(&mut low, start + period - off + l.dead, 1.0);
        }
        let Leg { name, high: rail, mid, ohms, .. } = l;
        for (gate, points) in [("h", &high), ("l", &low)] {
            let _ = write!(self.text, "Vg{gate}{name} g{gate}{name} 0 PWL(");
            for (i, (t, v)) in points.iter().enumerate() {
                let _ = write!(self.text, "{}{t:.12e} {v} ", if i % 6 == 5 { "\n+ " } else { "" });
            }
            self.text += ")\n";
        }
        let _ = write!(
            self.text,
            "Vh{name} {rail} h{name} 0\nVl{name} 0 l{name} 0\nVm{name} m{name} {mid} 0\n\
             Sh{name} h{name} m{name} gh{name} 0 closeh{name}\nSl{name} m{name} l{name} gl{name} 0 closel{name}\n\
             .model closeh{name} sw(vt=0.5 vh=0 ron={:e} roff=1e8)\n.model closel{name} sw(vt=0.5 vh=0 ron={:e} roff=1e8)\n\
             Dh{name} m{name} h{name} bodyh{name}\nDl{name} l{name} m{name} bodyl{name}\n\
             .model bodyh{name} d(is={is:e} n=1 rs={:e})\n.model bodyl{name} d(is={is:e} n=1 rs={:e})\n",
            ohms[0],
            ohms[1],
            ohms[0],
            ohms[1],
            is = (-l.vf / VT).exp(),
        );
        self
    }
    /// Heat in a leg, W.
    pub fn heat(l: &Leg) -> String {
        let Leg { name, high, mid, .. } = l;
        format!("v({high})*i(Vh{name})-v({mid})*i(Vm{name})")
    }
    /// Phases `Va<n>`, whose currents enter the motor. It has turned by `angle` at 0.
    pub fn motor(&mut self, nets: [&str; 3], [ohms, henries, kt, poles]: [f64; 4], angle: f64, speed: f64) -> &mut Deck {
        for (n, net) in nets.iter().enumerate() {
            let volts = kt / 1.5 * speed;
            let _ = write!(
                self.text,
                "Va{n} {net} a{n} 0\nRa{n} a{n} b{n} {ohms:e}\nLa{n} b{n} c{n} {henries:e}\n\
                 Ba{n} c{n} star V=-{volts:e}*sin({:e}+{:e}*time-{n}*2*pi/3)\n",
                angle * poles / 2.0,
                speed * poles / 2.0
            );
        }
        self.line("Rstar star 0 1e9")
    }
    /// Its torque, N m.
    pub fn torque(kt: f64, poles: f64, angle: f64, speed: f64) -> String {
        let phase = |n: usize| format!("i(Va{n})*sin({:e}+{:e}*time-{n}*2*pi/3)", angle * poles / 2.0, speed * poles / 2.0);
        format!("-{:e}*({}+{}+{})", kt / 1.5, phase(0), phase(1), phase(2))
    }
    /// The mean of an expression between two moments.
    pub fn mean(&mut self, what: &str, from: f64, to: f64) -> &mut Deck {
        let n = self.measures.len();
        let _ = writeln!(self.text, "Bmean{n} mean{n} 0 V={what}");
        self.measures.push(format!("meas tran got{n} avg v(mean{n}) from={from:e} to={to:e}"));
        self
    }

    /// The answers in the order in which they were asked for, `None` without a referee.
    pub fn run(&self, name: &str, step: f64, until: f64) -> Option<Vec<f64>> {
        if Command::new("ngspice").arg("--version").output().is_err() {
            println!("no ngspice: {name} is not compared with it");
            return None;
        }
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("switching");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{name}-{}.cir", std::process::id()));
        let control = format!(".control\ntran {step:e} {until:e} 0 {step:e} uic\n{}\n.endc\n.end\n", self.measures.join("\n"));
        std::fs::write(&file, self.text.clone() + &control).unwrap();
        let out = Command::new("ngspice").arg("-b").arg(&file).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        let answers = (0..self.measures.len()).map(|n| {
            let line = said.lines().find(|l| l.starts_with(&format!("got{n} "))).unwrap_or_else(|| panic!("{}: {said}", file.display()));
            line.split('=').nth(1).unwrap().split_whitespace().next().unwrap().parse().unwrap()
        });
        let answers = answers.collect();
        std::fs::remove_file(&file).unwrap();
        Some(answers)
    }
}
