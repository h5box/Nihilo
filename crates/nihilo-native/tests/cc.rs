//! The compile driver: what it keeps, what it does again, what it reports.

use nihilo_ir::Severity;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key, parallel};
use std::path::{Path, PathBuf};
use std::process::Command;

fn cache(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}
/// Files in a cache that clang made.
fn objects(cache: &Path) -> usize {
    std::fs::read_dir(cache).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "o")).count()
}

#[test]
fn builds_a_program_once() {
    let dir = cache("cc-once");
    let cc = Cc::new(&dir).unwrap();
    let src = cc.directory([("main.c", "#include \"n.h\"\nint main(void) { return N; }\n"), ("n.h", "#define N 7\n")]).unwrap();
    let built = |key| cc.object(&src.join("main.c"), HOST_FLAGS, key).unwrap();
    let exe = cc.link(&[built(Key::Path).path], &["-O2"], "exe").unwrap();
    assert_eq!(Command::new(&exe).status().unwrap().code(), Some(7));
    let made = std::fs::metadata(&exe).unwrap().modified().unwrap();
    assert_eq!(cc.link(&[built(Key::Path).path], &["-O2"], "exe").unwrap(), exe);
    assert_eq!(std::fs::metadata(&exe).unwrap().modified().unwrap(), made);
    assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with("new-")));
}

/// A header changes, but only in what this file does not use.
#[test]
fn unused_macros_cost_nothing() {
    let dir = cache("cc-text");
    let cc = Cc::new(&dir).unwrap();
    let build = |header: &str| {
        let src = cc.directory([("fw/main.c", "#include \"board.h\"\nint f(void) { return USED; }\n"), ("board.h", header)]).unwrap();
        let flags = [HOST_FLAGS.iter().map(|s| s.to_string()).collect(), vec![format!("-I{}", src.display())]].concat();
        cc.object(&src.join("fw/main.c"), &flags, Key::Text).unwrap().path
    };
    let first = build("#define USED 1\n#define OTHER 1\n");
    assert_eq!(build("#define USED 1\n#define OTHER 2\n"), first);
    assert_eq!(objects(&dir), 1);
    assert_ne!(build("#define USED 2\n#define OTHER 2\n"), first);
}

#[test]
fn errors_and_warnings_point_at_the_source() {
    let cc = Cc::new(&cache("cc-errors")).unwrap();
    let files =
        [("fw/bad.c", "int f(void) {\n    return x;\n}\n"), ("fw/odd.c", "int g(int a) {\n    int unused = a;\n    return 1;\n}\n")];
    let src = cc.directory(files).unwrap();
    let units = files.map(|(f, _)| (src.join(f), HOST_FLAGS.to_vec()));
    let d = cc.objects(&units, Key::Path).unwrap_err();
    assert_eq!(d.0.len(), 1, "{d:?}");
    let span = d.0[0].span.as_ref().unwrap();
    assert_eq!((span.file.as_str(), span.line, span.col), ("fw/bad.c", 2, 12));
    assert!(d.0[0].message.contains("undeclared identifier 'x'"));
    // Also when nothing has to be compiled any more.
    for _ in 0..2 {
        let w = cc.object(&units[1].0, HOST_FLAGS, Key::Path).unwrap().warnings;
        assert_eq!((w.0.len(), w.0[0].severity), (1, Severity::Warning));
    }
}

#[test]
fn a_missing_function_is_named() {
    let cc = Cc::new(&cache("cc-link")).unwrap();
    let src = cc.directory([("m.c", "int nowhere(void);\nint main(void) { return nowhere(); }\n")]).unwrap();
    let o = cc.object(&src.join("m.c"), HOST_FLAGS, Key::Path).unwrap();
    let d = cc.link(&[o.path], &["-fuse-ld=lld"], "exe").unwrap_err();
    assert_eq!(d.0.len(), 1, "{d:?}");
    assert!(d.0[0].message.contains("undefined symbol: nowhere"), "{d:?}");
    assert!(d.0[0].help.as_ref().unwrap().contains("m.c"), "{d:?}");
}

/// lld puts other letters in place of a %, the shell and make have their own ideas.
#[test]
fn a_cache_anywhere() {
    let cc = Cc::new(&cache("cc 50%% of 'é' #1 $x")).unwrap();
    let src = cc.directory([("m.c", "#include \"m.h\"\nint main(void) { return CODE; }\n"), ("m.h", "#define CODE 7\n")]).unwrap();
    let include = format!("-I{}", src.display());
    let flags = || HOST_FLAGS.iter().copied().chain([include.as_str()]);
    let o = cc.object(&src.join("m.c"), &flags().collect::<Vec<_>>(), Key::Text).unwrap();
    let exe = cc.link(&[o.path], &["-fuse-ld=lld"], "exe").unwrap();
    assert_eq!(std::process::Command::new(exe).status().unwrap().code(), Some(7));
}

/// After a crash of the machine files that were just written may be empty or full of zeros,
/// and nobody should have to know where they are.
#[test]
fn damaged_files_are_made_again() {
    let dir = cache("cc-damaged");
    let cc = || Cc::new(&dir).unwrap();
    let files = [("m.c", "#include \"m.h\"\nint main(void) { int odd; return CODE; }\n"), ("m.h", "#define CODE 7\n")];
    let build = || {
        let cc = cc();
        let src = cc.directory(files).unwrap();
        let flags = [HOST_FLAGS, &["-I", src.to_str().unwrap()]].concat();
        let objects = [Key::Path, Key::Text].map(|key| cc.object(&src.join("m.c"), &flags, key).unwrap());
        assert!(objects.iter().all(|o| o.warnings.0.len() == 1), "{objects:?}");
        let exe = cc.link(&[objects[1].path.clone()], &["-fuse-ld=lld"], "exe").unwrap();
        assert_eq!(Command::new(&exe).status().unwrap().code(), Some(7));
        exe
    };
    let exe = build();
    let mut all: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    all.extend(files.map(|(name, _)| cc().directory(files).unwrap().join(name)));
    all.retain(|p| p.is_file());
    assert!(all.len() >= 9, "{all:?}");
    type Damage = fn(&Path, Vec<u8>);
    let ways: [Damage; 3] = [
        |p, _| std::fs::write(p, "").unwrap(),
        |p, was| std::fs::write(p, vec![0; was.len()]).unwrap(),
        |p, _| std::fs::remove_file(p).unwrap(),
    ];
    for way in ways {
        // One at a time, for whatever else is still good, and then all of them.
        for some in all.chunks(1).chain([&all[..]]) {
            some.iter().for_each(|p| way(p, std::fs::read(p).unwrap()));
            assert_eq!(build(), exe, "{some:?}");
        }
    }
}

/// On a full disk the halves of files would take what little room is left.
#[test]
fn what_fails_leaves_nothing_behind() {
    let dir = cache("cc-left");
    let cc = Cc::new(&dir).unwrap();
    let count = || std::fs::read_dir(&dir).unwrap().count();
    let before = count();
    let impossible = "n".repeat(300);
    assert_eq!(cc.directory([("a.c", "int a;\n"), (impossible.as_str(), "")]).unwrap_err().code, "T001");
    assert_eq!(count(), before);
}

#[test]
fn many_at_a_time_in_order() {
    let items: Vec<usize> = (0..1000).collect();
    assert_eq!(parallel(&items, |i| i * i), items.iter().map(|i| i * i).collect::<Vec<_>>());
    assert!(parallel(&[0; 0], |i: &i32| *i).is_empty());
}
