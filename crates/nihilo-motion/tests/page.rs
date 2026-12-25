//! The page of a film in a real browser: poses like those of the engine, and pictures where they belong.

mod common;

use common::*;
use nihilo_motion::film::{Skin, Worn};
use nihilo_motion::space::*;
use nihilo_motion::*;
use std::path::Path;
use std::process::Command;

fn has_browser() -> bool {
    let ask = "process.exit(require('fs').existsSync(require('playwright').chromium.executablePath()) ? 0 : 1)";
    Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success())
}

/// Corners of a box around a solid, in the frame of the solid.
fn corners(s: Shape) -> Vec<V3> {
    let half = match s {
        Shape::Box { half } | Shape::Ellipsoid { half } => half,
        Shape::Ball { radius } => [radius; 3],
        Shape::Cylinder { radius, half } => [radius, radius, half],
        Shape::Capsule { radius, half } => [radius, radius, radius + half],
    };
    (0..8).map(|i| [0, 1, 2].map(|a| if i >> a & 1 == 1 { half[a] } else { -half[a] })).collect()
}

/// Every kind of solid and of joint, and names that would break a careless page.
fn odd() -> Bodies {
    read(
        r#"<mujoco model="odd &lt;/script&gt; {{data}}">
          <worldbody>
            <geom type="box" size="0.3 0.3 0.01" pos="0 0 -0.01"/>
            <body name="&lt;b&gt;base&lt;/b&gt; {{script}}" pos="0 0 0.1">
              <joint type="hinge" axis="0 0 1"/>
              <geom type="cylinder" size="0.05 0.1" mass="1"/>
              <body name="slide" pos="0.1 0 0.1" euler="0 40 0">
                <joint type="slide" axis="0 0 1"/>
                <geom type="capsule" size="0.03 0.08" mass="1"/>
                <body name="egg" pos="0 0 0.2">
                  <joint type="hinge" axis="0 1 0"/>
                  <geom type="ellipsoid" size="0.02 0.05 0.09" mass="1"/>
                </body>
              </body>
            </body>
            <body name="flyer" pos="-0.4 0 0.5"><freejoint/><geom type="sphere" size="0.06" mass="1"/></body>
            <body name="brick" pos="0 -0.5 0.5"><freejoint/><geom type="box" size="0.02 0.05 0.11" mass="1"/></body>
          </worldbody>
        </mujoco>"#,
    )
}

/// More joints than there are colours.
fn many() -> Bodies {
    let open: String = (0..10)
        .map(|i| {
            format!(
                r#"<body name="j{i}" pos="0 0 0.1"><joint type="hinge" axis="{} 1 0"/><geom type="box" size="0.02 0.03 0.05" mass="1"/>"#,
                i % 2
            )
        })
        .collect();
    read(&format!(r#"<mujoco model="many"><worldbody>{open}{}</worldbody></mujoco>"#, "</body>".repeat(10)))
}

#[test]
fn a_page_shows_the_film() {
    if !has_browser() {
        println!("node, Playwright or its Chromium is not installed: the page of a film was not tried");
        return;
    }
    let arm = read(SO101);
    let (odd, many) = (odd(), many());
    let axis = [2.0 / 3.0, -1.0 / 3.0, 2.0 / 3.0];
    let free = |t: f64, at: V3| {
        let Turn([w, x, y, z]) = Turn::about(axis, 1.7 * t);
        [at[0] + 0.1 * t, at[1], at[2] - 0.1 * t * t, w, x, y, z]
    };
    let mut jobs = Vec::new();
    for (b, name) in [(&arm, "so101"), (&odd, "odd"), (&many, "many")] {
        let at = |t: f64| -> Vec<Pose> {
            let q = |i: usize| (0.4 + 0.1 * i as f64) * (1.3 * t + i as f64).sin();
            let mut out: Vec<Pose> = Vec::new();
            for (i, l) in b.links.iter().enumerate() {
                let moved = match &l.joint {
                    Joint::Fixed => Pose::NONE,
                    Joint::Hinge(a) => Pose { at: [0.0; 3], turn: Turn::about(a.along, q(i)) },
                    Joint::Slide(a) => Pose::NONE.moved(scale(a.along, 0.1 * q(i))),
                    Joint::Free => {
                        let v = free(t, l.pose.at);
                        out.push(Pose { at: [v[0], v[1], v[2]], turn: Turn([v[3], v[4], v[5], v[6]]) });
                        continue;
                    }
                };
                let inside = l.pose.carry(moved);
                out.push(l.parent.map_or(inside, |p| out[p].carry(inside)));
            }
            out
        };
        let mut film = Film::new(b, 0.02, &(0..=100).map(|i| at(f64::from(i) * 0.02)).collect::<Vec<_>>());
        // Heat of all joints, and torque of those that turn; the fixed ones have none.
        for (i, l) in b.links.iter().enumerate().filter(|(_, l)| l.joint.axis().is_some()) {
            let k = i as f64;
            let over = |f: &dyn Fn(f64) -> f64| (0..=100).map(|p| f(f64::from(p) * 0.02)).collect::<Vec<_>>();
            let load = if matches!(l.joint, Joint::Slide(_)) { Quantity::Force } else { Quantity::Torque };
            film.curve(i, load, &over(&|t| 2.0 * (2.0 * t + k).sin() - 0.3 * k), Some(2.5));
            film.curve(i, Quantity::Temperature, &over(&|t| 25.0 + 4.0 * k * (1.0 - (-t).exp())), None);
        }
        if name == "odd" {
            // A wedge in the place of the egg.
            let corners = [[0.0, 0.0, 0.0], [60.0, 0.0, 0.0], [0.0, 40.0, 0.0], [0.0, 0.0, 90.0]];
            film.shapes.push(Skin::new(&corners, &[[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]));
            let pose = Pose { at: [0.01, 0.0, -0.02], turn: Turn::about([0.0, 0.0, 1.0], 0.5) };
            film.dress(b.link("egg").unwrap(), vec![Worn { shape: 0, pose, colour: Some("#c04020".into()) }]);
        }
        let times: Vec<f64> = (0..=20).map(|i| -0.05 + 0.1053 * f64::from(i)).collect();
        let poses: Vec<Vec<Pose>> = times.iter().map(|&t| film.poses(t)).collect();
        // Boxes around the solids of each link, in the world.
        let boxes: Vec<Vec<Vec<V3>>> = poses
            .iter()
            .map(|p| {
                let of = |(l, p): (&Link, &Pose)| -> Vec<V3> {
                    if name == "odd" && l.name == "egg" {
                        return [[0.0; 3], [0.06, 0.0, 0.0], [0.0, 0.04, 0.0], [0.0, 0.0, 0.09]]
                            .map(|c| p.apply(Pose { at: [0.01, 0.0, -0.02], turn: Turn::about([0.0, 0.0, 1.0], 0.5) }.apply(c)))
                            .into();
                    }
                    l.solids.iter().flat_map(|s| corners(s.shape).into_iter().map(move |c| p.carry(s.pose).apply(c))).collect()
                };
                b.links.iter().zip(p).map(of).collect()
            })
            .collect();
        jobs.push(serde_json::json!({
            "name": name, "title": b.name, "page": film.page(&b.name), "times": times, "poses": poses, "boxes": boxes,
            "links": b.links.iter().map(|l| &l.name).collect::<Vec<_>>(),
            "curves": film.curves.iter().map(|c| serde_json::json!({ "link": c.link, "quantity": c.quantity, "limit": c.limit,
                "values": times.iter().map(|t| c.at((t / film.every).clamp(0.0, 100.0))).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            // A box touches the box around it everywhere, the others only here and there.
            "exact": b.links.iter().map(|l| l.solids.len() == 1 && (matches!(l.solids[0].shape, Shape::Box { .. }) || l.name == "egg")).collect::<Vec<_>>(),
        }));
    }
    let empty = Film::new(&arm, 0.01, &[]);
    jobs.push(serde_json::json!({ "name": "empty", "title": "", "page": empty.page(""), "times": [0.0], "poses": [empty.poses(0.0)],
        "boxes": [], "curves": [], "links": arm.links.iter().map(|l| &l.name).collect::<Vec<_>>(), "exact": [] }));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("film-page");
    std::fs::create_dir_all(&dir).unwrap();
    let job = dir.join("job.json");
    std::fs::write(&job, serde_json::to_string(&jobs).unwrap()).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/common/page.js");
    let out = Command::new("node").arg(script).arg(&job).arg(&dir).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    println!("{said}");
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
}
