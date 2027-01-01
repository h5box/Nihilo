//! Words and numbers of hal_text.h against the C library of this computer, see text/main.c.

use nihilo_native::cc::{Cc, HOST_FLAGS, Key};

#[test]
fn as_the_c_library_has_it() {
    let cc = Cc::shared(&std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("text")).unwrap();
    let files = [("hal_text.h", include_str!("../fw/hal_text.h")), ("main.c", include_str!("text/main.c"))];
    let dir = cc.directory(files).unwrap();
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
    let objects = cc.objects(&[(dir.join("main.c"), flags)], Key::Path).unwrap_or_else(|d| panic!("{:#?}", d.0));
    let program = cc.link(&[objects[0].path.clone()], &[""; 0], "exe").unwrap();
    let out = std::process::Command::new(program).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
}
