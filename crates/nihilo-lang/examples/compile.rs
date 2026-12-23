//! Compiles a project directory and prints what came out.
//! `cargo run -p nihilo-lang --example compile -- <dir> [--json]`

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.iter().find(|a| !a.starts_with("--")).map_or(".", String::as_str);
    let project = match nihilo_lang::Project::load(Path::new(dir)) {
        Ok(p) => p,
        Err(d) => {
            eprintln!("{}", d.render(&Default::default()));
            std::process::exit(2);
        }
    };
    let c = nihilo_lang::compile(&project);
    eprintln!("{}", c.diags.render(&c.sources));
    let Some(d) = c.design else { std::process::exit(1) };
    if args.iter().any(|a| a == "--json") {
        println!("{}", serde_json::to_string_pretty(&d).unwrap());
        return;
    }
    for p in &d.parts {
        let def = &d.defs[p.def];
        let pins: Vec<String> = def
            .pins
            .iter()
            .zip(&p.pins)
            .map(|(pin, net)| format!("{}={}", pin.name, net.map_or("-", |n| d.nets[n].name.as_str())))
            .collect();
        println!("{:5} {:20} {:12} {:14} {}", p.refdes, p.path, def.name, p.source.mpn, pins.join(" "));
    }
}
