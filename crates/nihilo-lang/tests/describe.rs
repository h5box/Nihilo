//! What is read of all packages at once is what is read of each by itself.

use nihilo_lang::{Package, Project, describe, describe_all};
use std::borrow::Cow;
use std::collections::BTreeMap;

fn same(project: &Project) -> usize {
    let mut wrong = 0;
    let mut paths = Vec::new();
    for (path, all) in describe_all(project) {
        let alone = describe(project, path);
        wrong += usize::from(alone.is_err());
        match (&all, &alone) {
            (Ok(a), Ok(b)) => assert!(a == b, "{path}"),
            (Err(a), Err(b)) => assert_eq!(a.0, b.0, "{path}"),
            _ => panic!("{path}: {all:?} instead of {alone:?}"),
        }
        paths.push(path);
    }
    assert_eq!(paths, project.registry.paths().collect::<Vec<_>>());
    wrong
}

#[test]
fn the_registry() {
    assert_eq!(same(&Project::detached()), 0);
}

/// One that cannot be read takes those with it that use it, and no other. Two may use each other.
#[test]
fn packages_with_mistakes() {
    let mut project = Project::detached();
    let part = |name: &str, pad: &str| {
        format!(
            "part {name} {{ class resistor; pin 1 A passive; pin 2 B passive; footprint \"{pad}\" }}\nfootprint \"{pad}\" {{\n pad 1 rect 1mm x 1mm at -1mm 0mm\n pad 2 rect 1mm x 1mm at 1mm 0mm\n courtyard 4mm x 2mm\n}}\n"
        )
    };
    let lends = "part Lent { class resistor; pin 1 A passive; pin 2 B passive; footprint \"OF-B\" }\n";
    let sources = [
        ("aa/broken", format!("package \"1.0.0\"\n{}", part("lower", "X"))),
        ("aa/cycle-a", format!("package \"1.0.0\"\nuse aa/cycle-b\n{}{lends}", part("One", "OF-A"))),
        ("aa/cycle-b", format!("package \"1.0.0\"\nuse aa/cycle-a\n{}", part("Two", "OF-B"))),
        ("aa/user", format!("package \"1.0.0\"\nuse aa/broken\nuse passive\n{}", part("Three", "Y"))),
        ("zz/early", format!("package \"1.0.0\"\nuse zz/late\n{}", part("Four", "Z"))),
        ("zz/late", "package \"1.0.0\"\npart Five { nonsense }\n".into()),
        ("zz/missing", "package \"1.0.0\"\nuse zz/nowhere\n".into()),
    ];
    for (path, text) in sources {
        let files = BTreeMap::from([("package.nhl".to_string(), Cow::Owned(text.into_bytes()))]);
        project.registry.insert(Package { path: path.into(), files });
    }
    for path in ["aa/cycle-a", "aa/cycle-b"] {
        assert!(describe(&project, path).is_ok(), "{:?}", describe(&project, path));
    }
    assert_eq!(same(&project), 5);
}
