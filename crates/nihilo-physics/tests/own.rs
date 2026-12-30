//! What a thermometer feels of the device that it is part of.

mod support;

use nihilo_ir::{Often, PlacementHint};
use nihilo_physics::{has_thermometer, heat, own_warmth};
use support::{part, sentinel, sentinel_run};

/// Each scenario counts by itself, but for what happens only once in a while. The more heat, the warmer, and a little less than in
/// proportion, for warm air rises faster.
#[test]
fn every_scenario_says_how_much_too_warm() {
    let (mut d, l) = sentinel();
    let (names, env) = (["alarm", "day", "test"], part(&d, "env"));
    let runs: Vec<_> = names
        .iter()
        .zip([1.0, 0.25, 2.0])
        .map(|(name, share)| {
            let mut r = sentinel_run(&d);
            r.scenario = name.to_string();
            // Nothing but its parts, so that `heat` has the same to go by.
            let parts = &mut r.nodes[0].parts;
            parts.iter_mut().for_each(|p| (p.avg_watts, p.second_watts, p.avg_amps, p.second_amps) = (share * p.avg_watts, 0.0, 0.0, 0.0));
            r.nodes[0].pins.clear();
            r
        })
        .collect();
    let mut stories: Vec<_> = names.iter().map(|_| d.scenarios[0].clone()).collect();
    stories.iter_mut().zip(names).for_each(|(s, name)| (s.name, s.seldom) = (name.into(), None));
    stories[2].seldom = Some(Often { every: 86_400.0, reason: "it is a test".into() });
    d.scenarios = stories;
    let found = own_warmth(&d, &l, &runs);
    assert_eq!(found.iter().map(|x| x.part).collect::<Vec<_>>(), [env]);
    let rises = &found[0].rises;
    println!("{rises:?}");
    assert_eq!(rises.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["day", "alarm"]);
    let ratio = rises[1].1 / rises[0].1;
    assert!(rises[0].1 > 0.1 && (3.0..4.0).contains(&ratio), "{ratio}");
    // The board alone, asked for the heat of its parts.
    let watts: Vec<f64> = runs[0].nodes[0].parts.iter().map(|p| p.avg_watts).collect();
    let alone = heat(&d, &l, &watts, d.limits.ambient_c.max).parts.iter().find(|p| p.part == env).unwrap().junction_c;
    assert!((alone - d.limits.ambient_c.max - rises[1].1).abs() < 0.05 * rises[1].1, "{alone} {rises:?}");
    // One that is there for the heat of a part measures nothing else.
    assert!(has_thermometer(&d));
    let ldo = part(&d, "usb.ldo");
    d.parts[env].hints.push(PlacementHint::Feels { part: ldo });
    assert!(!has_thermometer(&d) && own_warmth(&d, &l, &runs).is_empty());
}
