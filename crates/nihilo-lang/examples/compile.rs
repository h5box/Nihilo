//! `cargo run -p nihilo-lang --example compile -- <project directory> [--json|--netlist]`
use nihilo_lang::{Project, compile};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut p = Project::load(Path::new(&args[0])).unwrap_or_else(|d| panic!("{}", d.0[0].message));
    if let Ok(dir) = std::env::var("NIHILO_REGISTRY") {
        p.registry.add_dir(Path::new(&dir));
    }
    let c = compile(&p);
    eprint!("{}", c.diags.render(&c.sources));
    let Some(d) = &c.design else { std::process::exit(1) };
    match args.get(1).map(String::as_str) {
        Some("--json") => println!("{}", serde_json::to_string_pretty(d).unwrap()),
        Some("--netlist") => {
            for (id, p) in d.parts.iter().enumerate() {
                println!(
                    "{:5} {:18} {:12} {:9} {}",
                    p.refdes,
                    p.path,
                    d.def(id).name,
                    p.value.map(|v| v.to_string()).unwrap_or_default(),
                    p.source.mpn
                );
            }
            for n in &d.nets {
                let pins: Vec<String> = n.pins.iter().map(|r| d.pin_path(*r)).collect();
                println!("{:12} {:?} {}", n.name, n.kind, pins.join(" "));
            }
        }
        _ => {}
    }
}
