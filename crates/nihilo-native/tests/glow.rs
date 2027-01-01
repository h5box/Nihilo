//! Whoever looks at the heat of a transistor a hundred times a second does not make a device that sleeps slow: the looks lie in one request.
//! Here they are held against the looks one by one.

mod fake;

use nihilo_ir::{PartClass, PartId};
use nihilo_native::session::{keep_answers, tally};
use nihilo_native::{RunOptions, Seconds, Session, run_scenario};

#[test]
fn looks_in_one_request_are_the_looks_one_by_one() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap();
    let mut sc = fake::scenario(&d, "alive").clone();
    sc.duration = 1.3;
    sc.expects.clear();
    let hot: Vec<PartId> = d.real_parts().map(|(part, _)| part).filter(|p| d.def(*p).class == PartClass::Transistor).collect();
    assert!(!hot.is_empty());
    let begun = || {
        let mut s: Session = fake::start(&image, &d, &sc);
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        s
    };
    let moments: Vec<f64> = (1..=120).map(|n| f64::from(n) / 100.0).collect();
    let (mut one, mut all) = (begun(), begun());
    let singly: Vec<Vec<Vec<f64>>> = (moments.iter())
        .map(|at| {
            one.run_until(*at).unwrap();
            one.heat(&hot).unwrap()
        })
        .collect();
    assert_eq!(all.glow(&hot, &moments).unwrap(), singly);
    assert_eq!((all.now(), all.report().unwrap()), (one.now(), one.report().unwrap()));
    assert!(singly[119].iter().flatten().any(|joules| *joules > 0.0));
    // A moment that is over, before any has been run to.
    assert!(all.glow(&hot, &[0.5]).is_err() && all.glow(&hot, &[1.25]).is_ok());

    // What a run reports does not hang on its strides, and a scenario takes a few requests a second, not hundreds.
    let strides = |strides: &[f64]| {
        let (mut s, mut seconds) = (begun(), Seconds::of_scenario(&d, &sc));
        let start = s.now();
        strides.iter().for_each(|to| seconds.run_until(&mut s, start, *to).unwrap());
        seconds.last_look(&mut s).unwrap();
        let mut r = s.finish().unwrap();
        seconds.note(&mut r);
        r.host_seconds = 0.0;
        r
    };
    let short: Vec<f64> = (1..=26).map(|n| if n == 26 { 1.3 } else { f64::from(n) * 0.05 }).collect();
    let in_short = strides(&short);
    assert!(in_short.nodes[0].parts.iter().any(|p| p.burst_joules > 0.0));
    assert_eq!(strides(&[1.3]), in_short);
    // Only what may be kept is counted.
    keep_answers();
    let image = nihilo_native::build(&p, &d).unwrap();
    let before = tally().asked;
    let mut whole = run_scenario(&mut fake::start(&image, &d, &sc), &d, &sc, &RunOptions::default()).unwrap();
    let asked = tally().asked - before;
    whole.host_seconds = 0.0;
    assert_eq!(whole, in_short);
    println!("{asked} requests");
    assert!((10..40).contains(&asked), "{asked} requests for 1.3 s");

    // Whoever goes on where others have been lets a process hear all of it again, looks and runs by turns.
    let goes = |to: &[f64]| {
        let mut s: Session = fake::start(&image, &d, &sc);
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        for at in to {
            s.glow(&hot, &[at - 0.1, *at]).unwrap();
            s.run_until(at + 0.1).unwrap();
        }
        s.heat(&hot).unwrap()
    };
    goes(&[0.2, 0.5]);
    let known = tally().known;
    assert_eq!(goes(&[0.2, 0.5, 0.8]), {
        let mut s = begun();
        s.run_until(0.9).unwrap();
        s.heat(&hot).unwrap()
    });
    assert!(tally().known >= known + 4);
}
