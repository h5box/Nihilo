//! The page that people see, held against the reports it is made from and opened
//! in a browser.

#[path = "view/scene.rs"]
mod scene;

use nihilo::view::page;
use scene::{Show, sentinel};

/// Pages to look at: `cargo test --test view -- --ignored write_pages`.
#[test]
#[ignore = "writes files for people"]
fn write_pages() {
    let dir = std::env::temp_dir().join("pages");
    std::fs::create_dir_all(&dir).unwrap();
    let mut show = Show::whole(sentinel());
    if let Ok(file) = std::env::var("LAYOUT") {
        let l: nihilo_ir::Layout = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        show.enclosure = Some(scene::case(&show.design, &l));
        show.physics = Some(scene::physics(&show.design, &l));
        show.layout = Some(l);
    }
    let t = std::time::Instant::now();
    let text = page(&show.scene());
    println!("{} bytes in {:?}", text.len(), t.elapsed());
    std::fs::write(dir.join("whole.html"), text).unwrap();
}
