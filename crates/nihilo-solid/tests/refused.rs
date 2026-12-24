//! What somebody gets wrong is answered with the name of the feature and what to do.

use nihilo_ir::solid::{Form, Loop, Pose, SolidSpec};
use nihilo_solid::build;

const HERE: Pose = Pose { at_mm: [0.0; 3], quat: [1.0, 0.0, 0.0, 0.0] };

fn plate() -> SolidSpec {
    SolidSpec::new("arm", "").add("plate", Form::Box { low: [0.0; 3], high: [40.0, 20.0, 4.0] }, &[HERE])
}

fn hole(radius: f64) -> Form {
    Form::Cylinder { radius, height: 10.0 }
}

#[track_caller]
fn refused(s: &SolidSpec, message: &str, help: &str) {
    let e = build(s).expect_err("it should not be possible");
    assert_eq!(e.code, "M003");
    assert!(e.message.contains(message), "{}", e.message);
    assert!(e.help.as_ref().is_some_and(|h| h.contains(help)), "{:?}", e.help);
}

#[test]
fn every_mistake_names_its_feature() {
    let above = Pose::at(20.0, 10.0, 4.0);
    refused(&plate().cut("hole", hole(3.0), &[above]), "arm/hole changes nothing", "check its place");
    refused(&plate().cut("hole", hole(-3.0), &[HERE]), "arm/hole has a length that is not above zero", "above zero");
    refused(&plate().cut("hole", hole(f64::NAN), &[HERE]), "arm/hole", "above zero");
    refused(&plate().cut("hole", hole(3.0), &[]), "arm/hole has no place", "where it stands");
    refused(&plate().cut("all", hole(90.0), &[Pose::at(0.0, 0.0, -1.0)]), "arm/all leaves nothing", "less than all");
    refused(&plate().add("plate", hole(3.0), &[above]), "arm/plate has the name", "its own name");
    refused(&plate().add("post", hole(3.0), &[Pose::at(20.0, 10.0, 5.0)]), "arm falls into 2 pieces", "reach into");
    refused(&SolidSpec::new("arm", ""), "arm has no features", "add a first form");
    refused(&SolidSpec::new("arm", "").cut("hole", hole(3.0), &[HERE]), "arm/hole leaves nothing", "add a form first");
    let crossed = Loop::polygon(&[[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]]);
    let crossed = Form::Prism { outline: crossed.into(), height: 3.0 };
    refused(&plate().add("bow", crossed, &[above]), "arm/bow has an outline", "crossing");
}

#[test]
fn edges_are_found_by_the_names_of_sides() {
    refused(&plate().round("soft", 1.0, &[("plat.top", "plate.side")]), "speaks of plat, which is no earlier", "are plate");
    refused(&plate().round("soft", 1.0, &[("plate.up", "plate.side")]), "plate has no side up", "left, right, front, back, bottom, top");
    refused(&plate().round("soft", 1.0, &[("plate.top", "plate.bottom")]), "finds no edge at which plate.top meets", "sides that touch");
    refused(&plate().round("soft", 1.0, &[]), "names no edges", "between which sides");
    refused(&plate().round("soft", 30.0, &[("plate.top", "plate.left")]), "arm/soft", "smaller");
    let prism = Form::Prism { outline: Loop::rect([0.0; 2], [9.0; 2]).into(), height: 3.0 };
    let s = SolidSpec::new("arm", "").add("bar", prism, &[HERE]);
    refused(&s.round("soft", 1.0, &[("bar.side9", "bar.top")]), "bar has no side side9", "side1 to side4");
}
