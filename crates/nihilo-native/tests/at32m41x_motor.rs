//! Artery's program for its own motor board as a witness: the field-oriented control of a motor with Hall sensors for
//! an AT32M412, as Artery publishes it, on a board after Artery's schematic. The amplifiers of the chip measure the
//! currents over the transistors, its comparator watches the shunt. `tools/at32-motor.sh` fetches the program; nothing
//! of it is in this repository.

mod cpu;

use cpu::{directory, referee, run};
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::Path;

const PROGRAM: &str = "/opt/nihilo-at32-motor";
const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/at32m41x/motor");

/// What the project files for Artery's own tools name
const SHARED: &str = "mc_comm_uart mc_curr_decoupling mc_curr_fdbk mc_delay mc_encoder mc_field_weakening mc_flash_data_table_foc \
     mc_foc mc_foc_esc_state_hall mc_foc_globals mc_foc_sensorless mc_hall mc_math mc_pid_controller motor_control_foc \
     user_interface_foc";
const DSP: &str = "BasicMathFunctions CommonTables FastMathFunctions InterpolationFunctions";

/// Builds the project as it is. False if the compiler for which its core has been compiled is not there.
fn image(dir: &Path) -> bool {
    let Some(gcc) = referee(&["arm-none-eabi-gcc"]) else { return false };
    let own = format!("{PROGRAM}/at32m412_lv_motor_ev/at32m412/pmsm_foc_hall_sensor");
    let library = format!("{PROGRAM}/libraries/AT32M412_416_Firmware_Library");
    let device = format!("{library}/cmsis/cm4/device_support");
    let core = ["-mcpu=cortex-m4", "-mthumb", "-mfpu=fpv4-sp-d16", "-mfloat-abi=hard"];
    let mut flags: Vec<String> = core.iter().map(|f| f.to_string()).collect();
    let more = ["-O2", "-ffunction-sections", "-fdata-sections", "-w", "-std=gnu11"];
    let defines = ["-DAT32M412CBT7", "-DUSE_STDPERIPH_DRIVER", "-DARM_MATH_CM4"];
    flags.extend(more.iter().chain(&defines).map(|f| f.to_string()));
    let headers = [
        format!("{own}/inc"),
        format!("{PROGRAM}/mclib/inc"),
        format!("{PROGRAM}/mclib/src"),
        format!("{library}/drivers/inc"),
        format!("{library}/cmsis/cm4/core_support"),
        device.clone(),
        format!("{PROGRAM}/libraries/dsp/Include"),
    ];
    flags.extend(headers.iter().map(|d| format!("-I{d}")));
    let mut sources = vec![format!("{device}/startup/gcc/startup_at32m412_416.s")];
    for dir in [format!("{own}/src"), format!("{library}/drivers/src"), device] {
        let files = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path().display().to_string());
        sources.extend(files.filter(|f| f.ends_with(".c")));
    }
    sources.extend(DSP.split(' ').map(|f| format!("{PROGRAM}/libraries/dsp/Source/{f}/{f}.c")));
    sources.extend(SHARED.split_whitespace().map(|f| format!("{PROGRAM}/mclib/src/{f}.c")));
    sources.sort();
    let mut objects = Vec::new();
    for (n, source) in sources.iter().enumerate() {
        let object = dir.join(format!("{n}.o")).display().to_string();
        let mut args: Vec<&str> = flags.iter().map(String::as_str).collect();
        args.extend(["-c", source, "-o", &object]);
        run(&gcc, &args);
        objects.push(object);
    }
    let (script, elf) = (format!("{own}/at32_ide - proj/ldscripts/AT32M412xB_FLASH.ld"), dir.join("motor.elf").display().to_string());
    let kernel = format!("-L{PROGRAM}/mclib/src");
    let mut args = core.to_vec();
    args.extend(["-T", &script, "-Wl,--gc-sections", "--specs=nano.specs", "--specs=nosys.specs", "-o", &elf]);
    args.extend(objects.iter().map(String::as_str));
    args.extend([kernel.as_str(), "-lmc_foc_kernal", "-lm"]);
    run(&gcc, &args);
    run("arm-none-eabi-objcopy", &["-O", "binary", &elf, dir.join("motor.bin").to_str().unwrap()]);
    true
}

#[test]
fn arterys_program_turns_its_motor() {
    if !Path::new(PROGRAM).exists() {
        eprintln!("skipped: Artery's program for its motor board is not installed, see tools/at32-motor.sh");
        return;
    }
    let dir = directory("at32m41x-motor");
    if !image(&dir) {
        eprintln!("skipped: arm-none-eabi-gcc is not installed");
        return;
    }
    let bench = "packages/at32-bench";
    std::fs::create_dir_all(dir.join(bench)).unwrap();
    std::fs::copy(format!("{HERE}/main.nhl"), dir.join("main.nhl")).unwrap();
    for file in ["package.nhl", "motor.c", "halls.c", "desk.c"] {
        std::fs::copy(format!("{HERE}/{bench}/{file}"), dir.join(bench).join(file)).unwrap();
    }
    let manifest = "[device]\nname = \"at32-motor\"\nhardware = \"main.nhl\"\nfirmware = [\"motor.bin\"]\n";
    std::fs::write(dir.join("nihilo.toml"), manifest).unwrap();
    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
    let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let sc = &d.scenarios[0];
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
    let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
    let node = &report.nodes[0];
    println!("{:#?} {:#?}", node.consoles, node.log);
    assert!(node.log.is_empty());
    let answers: Vec<i32> = node.consoles["desk"].lines().map(|l| l.strip_prefix("ok ").unwrap().parse().unwrap()).collect();
    let [ready, 0, 0, 0, running, idle, loaded @ .., told, 0, 0, stops] = &answers[..] else { panic!("other answers") };
    // ESC_STATE_SAFETY_READY, _RUNNING, _FREE_RUN
    assert_eq!((*ready, *running, *stops), (1, 4, 5));
    let truth: Vec<f64> = node.consoles["halls"].lines().map(|l| l.strip_suffix(" rpm").unwrap().parse().unwrap()).collect();
    let [idling, before, after] = truth[..] else { panic!("{truth:?}") };
    assert!((idling - 1000.0).abs() < 20.0, "{truth:?} rpm");
    // Its regulator takes seconds to make good what a load has taken from the speed, but it knows how fast it turns.
    assert!((*told as f64 - after).abs() < 0.02 * after, "{told} instead of {truth:?}");
    // The load wants 0.04 Nm at 1000 rpm, 0.04 / 0.02843 A. The program counts them in 58.7 A / 32767, CURRENT_BASE in
    // mc_foc_globals.h, for transistors of 2.6 mohm; these have 2.1 and see less.
    assert_eq!(loaded.len(), 5);
    let amps = (loaded.iter().sum::<i32>() as f64 / 5.0 - *idle as f64) * 58.7 / 32767.0;
    let expected = 0.04 * (before + after) / 2000.0 / 0.02843 * 2.1 / 2.6;
    assert!((amps / expected - 1.0).abs() < 0.1, "{amps} A instead of {expected}");
}
