//! A bus servo that lifts a weight is as strong in a machine as in a device where the weight is a part on
//! its shaft: its gears lose a share of what they pass on, so it has to know what hangs on them.

mod fake;
mod machines;

use machines::{made, written};
use nihilo_ir::Fidelity;
use nihilo_ir::machine::MachineAction;

/// A bar whose middle is 0.1 m from the hinge; upright at 0 degrees.
const MASS: f64 = 1.2;
const LENGTH: f64 = 0.2;
const WIDTH: f64 = 0.001;

const DEVICE: &str = "use passive, mcu/ch32v003, firmware/sts-servo, servo/sts3215, world/bench-supply
device Lifter {
    net V3V3 3.3V
    net V12 12V
    net GND ground
    net DATA
    mcu: Ch32v003
    mcu.VDD -- V3V3
    mcu.VSS -- GND
    mcu.uart(bus).tx -- rbus: Res(1k) -- DATA
    mcu.uart(bus).rx -- DATA
    V3V3 -- rup: Res(10k) -- DATA
    one: Sts3215C018(id: 1)
    one.VCC -- V12
    one.GND -- GND
    one.bus -- DATA
    harness {
        logic: BenchSupply
        logic.P -- V3V3
        logic.N -- GND
        motors: BenchSupply
        motors.P -- V12
        motors.N -- GND
        // more
    }
}
";
const FIRMWARE: &str = r#"#include "board.h"
#include "hal.h"
#include "sts_servo.h"
int main(void) {
    static const uint8_t id[] = {1}, goal[] = {(2048 + 1024) & 255, (2048 + 1024) >> 8};
    uint8_t packet[24];
    hal_init();
    hal_uart_init(BOARD_BUS, 1000000);
    hal_sleep_ms(20);
    hal_uart_write(BOARD_BUS, packet, servo_sync_write(packet, id, 1, SERVO_REG_GOAL, goal, 2));
    for (;;)
        hal_sleep_ms(100);
}
"#;
const WEIGHT: &str = r#"package "1.0.0"
brief "A bar on a shaft"
part Weight {
    class harness
    brief "Tells its angle every 10 ms"
    param inertia number 1
    param pull number 1
    pin 1 HINGE passive
    port hinge SHAFT { shaft HINGE }
    behavior "weight.c" { symbol weight }
}
"#;
const MODEL: &str = r#"#include "nh_model.h"
#include <math.h>
#include <stdio.h>
static void wake(nh_part *p, void *state) {
    (void)state;
    double angle = nh_angle(p, PIN_HINGE);
    nh_torque(p, PIN_HINGE, nh_param(p, PARAM_PULL) * sin(angle));
    if (nh_now(p) % (10 * NH_MS) == 0) {
        char line[32];
        int n = snprintf(line, sizeof line, "%.6f\n", angle);
        for (int i = 0; i < n; i++)
            nh_console(p, (uint8_t)line[i]);
    }
    nh_wake_at(p, nh_now(p) + 50 * NH_US);
}
static void power(nh_part *p, void *state, bool on) {
    if (on) {
        nh_inertia(p, PIN_HINGE, nh_param(p, PARAM_INERTIA));
        wake(p, state);
    }
}
const nh_model weight = {.name = "weight", .power = power, .wake = wake};
"#;
const ALONE: &str = "scenario lifts for 1.2s {
    at 0ms set logic.volts 3.3V
    at 0ms set motors.volts 12V
}
";
/// On its stop the servo is asked to go on, and without a supply the bar comes down on the other one.
const STOPS: &str = "scenario pushes for 1s {
    pose pivot 0deg
    at 0ms set lifter/logic.volts 3.3V
    at 0ms set lifter/motors.volts 12V
}
scenario comes-down for 2s { pose pivot -40deg }
";
const MACHINE: &str = "use lifter
machine Lifts {
    link stand { box 80mm x 80mm x 60mm; mass 1kg }
    link bar { box 1mm x 1mm x 200mm; mass 1.2kg }
    joint pivot from stand to bar {
        hinge y
        at 0mm 0mm 60mm
        range -400deg..400deg
        drive lifter/one.OUT ratio 1
        safe coast
    }
    lifter: Lifter { on stand at 0mm 0mm 5mm }
}
scenario lifts for 1.2s {
    pose pivot 0deg
    at 0ms set lifter/logic.volts 3.3V
    at 0ms set lifter/motors.volts 12V
}
";

fn machine(name: &str, source: &str) -> machines::Made {
    made(&written(
        name,
        &[
            ("nihilo.toml", "[machine]\nname = \"lifts\"\n"),
            ("hw/main.nhl", source),
            ("lifter/nihilo.toml", "[device]\nname = \"lifter\"\nfirmware = [\"fw/main.c\"]\n"),
            ("lifter/hw/main.nhl", DEVICE),
            ("lifter/fw/main.c", FIRMWARE),
        ],
    ))
}

/// Gears rub, and what rubs only slows down: a joint that has run against its stop stays there, and nothing is
/// stronger there than the motor with the weight.
#[test]
fn a_joint_on_its_stop_stays_there() {
    let source = MACHINE.replace("-400deg..400deg", "-60deg..60deg") + STOPS;
    let m = machine("servo-stops", &source);
    for (name, stop) in [("pushes", 60.0_f64), ("comes-down", -60.0)] {
        let played = m.play(&m.with(name, &[]), Fidelity::Fast, &[]);
        let link = &played.motion.links[m.stand.moving.joints[0]];
        let there = link.angle.iter().position(|a| (a - stop.to_radians()).abs() < 1e-3);
        let there = there.unwrap_or_else(|| panic!("{name}: ends at {:?}", link.angle.last()));
        let off = link.angle[there..].iter().map(|a| (a - stop.to_radians()).abs()).fold(0.0, f64::max);
        assert!(off < 5e-3, "{name}: {off} rad off its stop");
        // The stall torque of the servo at 12 V is 3 Nm; the blow itself takes a millisecond or two.
        let torque = link.torque[there + 10..].iter().fold(0.0_f64, |m, t| m.max(t.abs()));
        assert!(torque < 3.5, "{name}: {torque} Nm");
    }
}

/// A hand comes at any moment, and the servo looks at what its gears pass on in the middle of a step of the bodies. What
/// stops the joint within that step is the hand's, millions of Nm for a moment, and no load of the gears.
#[test]
fn a_hand_may_come_at_any_moment() {
    let m = machine("servo-held", MACHINE);
    let (mut way, mut torque) = (0.0_f64, 0.0_f64);
    for i in 0..24 {
        let at = 0.3 + i as f64 * 0.013_110_905_585;
        let played = m.play(&m.with("lifts", &[(at, MachineAction::Block { joint: 0, hold: None })]), Fidelity::Fast, &[]);
        let (track, link) = (&played.motion.at, &played.motion.links[m.stand.moving.joints[0]]);
        // The servo looks at its motor once in a millisecond, and a step that has begun lasts for half of one.
        let held = track.iter().position(|t| *t >= at + 2e-3).unwrap();
        let off = link.angle[held..].iter().map(|a| (a - link.angle[held]).abs()).fold(0.0, f64::max);
        let most = link.torque[held..].iter().map(|t| t.abs()).fold(0.0, f64::max);
        println!("held at {at} s: it goes on by {off} rad, and its gears pass on {most} Nm");
        (way, torque) = (way.max(off), torque.max(most));
    }
    // 3 Nm is the stall torque of the servo.
    assert!(way < 1e-3 && torque < 3.5, "{way} rad, {torque} Nm");
}

#[test]
fn a_weight_is_as_heavy_on_a_link_as_on_a_shaft() {
    // The box of a link stands upright above its joint, its middle half its length away.
    let inertia = MASS * (LENGTH * LENGTH / 3.0 + WIDTH * WIDTH / 12.0);
    let pull = MASS * 9.81 * LENGTH / 2.0;
    let weight = format!("bar: Weight(inertia: {inertia:.9}, pull: {pull:.9})\n        bar.hinge -- one.out");
    let device = DEVICE.replace("world/bench-supply", "world/bench-supply, test/weight").replace("// more", &weight);
    let root = written(
        "servo-device",
        &[
            ("nihilo.toml", "[device]\nname = \"lifter\"\nfirmware = [\"fw/main.c\"]\n"),
            ("hw/main.nhl", &(device + ALONE)),
            ("fw/main.c", FIRMWARE),
            ("packages/test/weight/package.nhl", WEIGHT),
            ("packages/test/weight/weight.c", MODEL),
        ],
    );
    let p = nihilo_lang::Project::load(&root).unwrap();
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let report = fake::run(&image, &d, "lifts");
    let alone: Vec<f64> = report.nodes[0].consoles["bar"].lines().map(|l| l.parse().unwrap()).collect();

    let m = machine("servo-machine", MACHINE);
    let played = m.play(&m.with("lifts", &[]), Fidelity::Fast, &[]);
    let angles = &played.motion.links[m.stand.moving.joints[0]].angle;
    let mut worst: f64 = 0.0;
    for (i, a) in alone.iter().enumerate() {
        let t = i as f64 * 0.01;
        let at = played.motion.at.iter().position(|x| (x - t).abs() < 1e-9).unwrap();
        worst = worst.max((a - angles[at]).abs());
    }
    assert!(alone.len() > 100 && *alone.last().unwrap() > 1.0, "{alone:?}");
    assert!(worst < 0.002, "{worst} rad apart");
}
