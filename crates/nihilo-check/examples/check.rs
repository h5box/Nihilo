//! `cargo run -p nihilo-check --example check -- <project directory>`
fn main() {
    let dir = std::env::args().nth(1).expect("a project directory");
    let p = nihilo_lang::Project::load(std::path::Path::new(&dir)).unwrap_or_else(|d| panic!("{}", d.0[0].message));
    let c = nihilo_lang::compile(&p);
    let Some(d) = &c.design else {
        eprint!("{}", c.diags.render(&c.sources));
        std::process::exit(1)
    };
    let started = std::time::Instant::now();
    let found = nihilo_check::check(d);
    print!("{}", found.render(&c.sources));
    println!("{} parts, {} findings, {:.2} ms", d.parts.len(), found.0.len(), started.elapsed().as_secs_f64() * 1e3);
}
