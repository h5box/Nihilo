//! Transfers as one event: who hears what over which wires, in the real circuit. The parts of
//! tests/registry/test/talk say what a scenario types and note what they hear.

mod fake;

use nihilo_ir::{Action, Design, Fidelity, Scenario, SimReport};
use nihilo_native::{Image, Injection, RunOptions, Session, SessionOptions, run_scenario};
use std::collections::BTreeMap;
use std::sync::Mutex;

const HEAD: &str = "use test/talk, passive, diode/1n4148w, switch/ts1187a, transistor/ao3400a, world/bench-supply, world/terminal\n";

/// Builds a device of these statements in the harness and on the board, and one scenario.
fn build(board: &str, harness: &str, story: &str) -> (Design, Image) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    let source = format!(
        "{HEAD}device Talk {{
    net VDD 5V
    net GND ground
{board}
    harness {{
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
{harness}
    }}
}}
scenario it for 500ms {{
{story}
}}
"
    );
    let p = fake::project(&source);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}\n{source}", e.render(&Default::default())));
    (d, image)
}

/// Everything each part has noted. A line of the harness like `a.TX -- r: Res(22ohm) -- b.RX` puts
/// the resistor on the board, where real parts belong.
fn play(board: &str, harness: &str, story: &str) -> BTreeMap<String, Vec<String>> {
    let (mut on_board, mut around) = (board.to_string(), String::new());
    for line in harness.lines() {
        let ends: Vec<&str> = line.trim().split(" -- ").collect();
        let [from, part, to] = ends[..] else {
            around += &format!("{line}\n");
            continue;
        };
        if !part.contains("Res(") && !part.contains("Cap(") {
            around += &format!("{line}\n");
            continue;
        }
        let mut end = |pin: &str, net: String| {
            if pin.contains('.') {
                on_board += &format!("net {net}\n");
                around += &format!("{pin} -- {net}\n");
                return net;
            }
            pin.to_string()
        };
        let name = part.split(':').next().unwrap().to_uppercase();
        let (from, to) = (end(from, format!("{name}_FROM")), end(to, format!("{name}_TO")));
        on_board += &format!("{from} -- {part} -- {to}\n");
    }
    let (d, image) = build(&on_board, &around, story);
    let r = fake::run(&image, &d, "it");
    assert!(r.checks.iter().all(|c| c.passed), "{:?}", r.checks);
    notes(&r)
}

fn notes(r: &SimReport) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in &r.nodes[0].log {
        out.entry(l.part.clone()).or_default().push(format!("{}{}", if l.fault { "FAULT " } else { "" }, l.text));
    }
    out
}

/// What a part has noted, without the times.
fn of(all: &BTreeMap<String, Vec<String>>, part: &str) -> Vec<String> {
    let cut = |s: &String| s.split(" at ").next().unwrap().to_string();
    all.get(part).map(|l| l.iter().map(cut).collect()).unwrap_or_default()
}

/// The time in a note, us.
fn time(note: &str) -> f64 {
    note.rsplit_once(" at ").unwrap().1.strip_suffix(" us").unwrap().parse().unwrap()
}

const PAIR: &str = "
        a: Serial(@A)
        b: Serial(@B)
        a.GND -- GND
        b.GND -- GND";

fn serial(a: &str, b: &str, wires: &str, story: &str) -> BTreeMap<String, Vec<String>> {
    play("", &format!("{}\n{wires}", PAIR.replace("@A", a).replace("@B", b)), story)
}

const CROSSED: &str = "a.TX -- b.RX\nb.TX -- a.RX";

#[test]
fn a_character_takes_ten_bits() {
    let heard = serial("115200baud", "115200baud", CROSSED, "at 1ms send a \"Uz\"\nat 1ms send b \"!\"");
    assert_eq!(of(&heard, "b"), ["heard 55", "heard 7a"]);
    assert_eq!(of(&heard, "a"), ["heard 21"]);
    let bit = 1e6 / 115200.0;
    assert!((time(&heard["b"][0]) - 1000.0 - 10.0 * bit).abs() < 0.002, "{heard:?}");
    assert!((time(&heard["b"][1]) - 1000.0 - 20.0 * bit).abs() < 0.002, "{heard:?}");
}

#[test]
fn wires_that_are_wrong_carry_nothing() {
    // Outputs on outputs, inputs on inputs.
    let heard = serial("115200baud", "115200baud", "a.TX -- b.TX\na.RX -- b.RX", "at 1ms send a \"U\"");
    assert!(of(&heard, "a").is_empty() && of(&heard, "b").is_empty(), "{heard:?}");
    // One wire is cut: the other goes on.
    let heard = serial("115200baud", "115200baud", "b.TX -- a.RX", "at 1ms send a \"U\"\nat 1ms send b \"V\"");
    assert_eq!((of(&heard, "a"), of(&heard, "b").len()), (vec!["heard 56".to_string()], 0));
    // A short to ground is a line that never rises.
    let heard = serial("115200baud", "115200baud", "a.TX -- b.RX\nb.RX -- r: Res(22ohm) -- GND", "at 1ms send a \"U\"");
    assert_eq!(of(&heard, "b"), ["heard 00 bad break"]);
}

#[test]
fn a_series_resistor_is_no_obstacle_until_it_is_slow() {
    let wires = |ohms: &str| format!("a.TX -- r: Res({ohms}) -- b.RX\nb.RX -- c: Cap(100pF) -- GND");
    // 100 pF and 100 ohm are 10 ns, far below a bit of 1 us.
    let heard = serial("1000000baud", "1000000baud", &wires("100ohm"), "at 1ms send a \"U\"");
    assert_eq!(of(&heard, "b"), ["heard 55"]);
    // With 100 kohm the time constant is 10 us, and no edge gets through.
    let heard = serial("1000000baud", "1000000baud", &wires("100kohm"), "at 1ms send a \"U\"");
    assert_ne!(of(&heard, "b"), ["heard 55"]);
}

/// A hundred resistors in a row are one of a hundred times as much, as the plugs of sixty boards on one cable are.
#[test]
fn a_wire_may_have_any_number_of_nets() {
    let pair = PAIR.replace("@A", "1000000baud").replace("@B", "1000000baud");
    let end = "b.RX -- c: Cap(100pF) -- GND";
    let nets: String = (1..100).map(|i| format!("net N{i}\n")).collect();
    let at = |i: usize| {
        if i == 0 {
            "a.TX".into()
        } else if i == 100 {
            "b.RX".into()
        } else {
            format!("N{i}")
        }
    };
    // 2 kohm and 100 pF are far below a bit of 1 us, 100 kohm are ten of them.
    for (ohms, passes) in [(20, true), (1000, false)] {
        let row: String = (0..100).map(|i| format!("{} -- r{i}: Res({ohms}ohm) -- {}\n", at(i), at(i + 1))).collect();
        let one = format!("a.TX -- r: Res({}ohm) -- b.RX\n", 100 * ohms);
        let [many, one] =
            [(&nets, row), (&String::new(), one)].map(|(nets, wires)| play(nets, &format!("{pair}\n{wires}{end}"), "at 1ms send a \"U\""));
        assert_eq!((many.get("b"), of(&many, "b") == ["heard 55"]), (one.get("b"), passes));
    }
}

#[test]
fn a_receiver_at_another_rate_hears_something_else() {
    let at = |own: &str| of(&serial("100000baud", &format!("100000baud, own: {own}"), CROSSED, "at 1ms send a \"Uz\""), "b");
    // The middle of the last bit is 9.5 bits away: 5 % and it is another bit.
    for fine in ["100000baud", "97000baud", "103000baud"] {
        assert_eq!(at(fine), ["heard 55", "heard 7a"], "{fine}");
    }
    for wrong in ["9600baud", "50000baud", "93000baud", "115200baud", "200000baud"] {
        assert_ne!(at(wrong), ["heard 55", "heard 7a"], "{wrong}");
    }
    // 0x55 is a square wave, and at twice the rate each bit is two: 0 0110 0110 and then, where the
    // stop bit should be, a 0.
    let twice = at("200000baud");
    // The runtime says what no receiver knows, so that a model can put it into words.
    assert_eq!(twice[..2], ["heard 66 bad", "it was sent with 100000 baud"], "{twice:?}");
}

/// On the bench there is only noise in the buffer; the reason is said once.
#[test]
fn a_chip_at_another_rate_is_told() {
    let at = |own: &str, text: &str| {
        let board = format!("net FAR\nchip: SerialChip(115200baud, own: {own})\nchip.VCC -- VDD\nchip.GND -- GND\nchip.RX -- FAR");
        let harness = "a: Serial(9600baud)\na.GND -- GND\na.TX -- FAR";
        let all = play(&board, harness, &format!("at 1ms send a \"{text}\""));
        let said = all.get("chip").cloned().unwrap_or_default();
        said.into_iter().filter(|l| l.starts_with("its serial input") || l.starts_with("FAULT")).collect::<Vec<_>>()
    };
    let said = "its serial input RX listens with 115200 baud, but what comes has 9600 baud";
    assert_eq!(at("115200baud", "$GP"), [said]);
    assert!(at("9600baud", "$GP").is_empty() && at("9800baud", "$GP").is_empty());
    // A break is zeros at a lower rate.
    assert!(at("115200baud", "\\0").is_empty());
}

#[test]
fn parity_is_checked() {
    let both = |a: u8, b: u8| {
        let (a, b) = (format!("115200baud, mode: {a}"), format!("115200baud, own: 115200baud, mode: {b}"));
        of(&serial(&a, &b, CROSSED, "at 1ms send a \"UW\""), "b")
    };
    assert_eq!(both(4, 4), ["heard 55", "heard 57"]);
    assert_eq!(both(8, 8), ["heard 55", "heard 57"]);
    assert_eq!(both(4, 8), ["heard 55 bad", "heard 57 bad"]);
    // A receiver without parity takes the bit for a stop bit: 0x55 has an even number of ones.
    assert_eq!(both(4, 0), ["heard 55 bad", "heard 57"]);
}

/// A receiver that is switched on while a character is on its way, told as a message and as edges. Most wait for a line that
/// falls. That of an ESP32-C3 takes a line that is low for a start bit; what a real one made of these bytes stands in
/// examples/truth/records/fifth-revision-0.4.txt: right up to half a bit, then 0x01 is 0xc0, 0x00 is 0x80 and 0xff nothing.
#[test]
fn a_receiver_that_comes_late() {
    let heard = |sender: &str, byte: u8, late: f64, at_once: bool| {
        let own = format!("100000baud, own: 100000baud, mode: {}, from: {}us", if at_once { 32 } else { 0 }, 1000.0 + 10.0 * late);
        let harness = format!(
            "a: {sender}(100000baud, more: {})\na.GND -- GND\nb: Serial({own})\nb.GND -- GND\na.TX -- b.RX\n",
            byte.wrapping_sub(b'!')
        );
        of(&play("", &harness, "at 1ms send a \"!\""), "b")
    };
    for sender in ["Serial", "BitTerminal"] {
        let of = |byte: u8, late: f64, at_once: bool| heard(sender, byte, late, at_once).join(", ");
        for (byte, whole, torn) in [(1, "heard 01", "heard c0"), (0, "heard 00", "heard 80"), (0xff, "heard ff", "")] {
            assert_eq!(of(byte, -0.1, false), whole, "{sender} {byte}");
            assert_eq!(of(byte, 0.4, true), whole, "{sender} {byte}");
            assert_eq!(of(byte, 0.6, true), torn, "{sender} {byte}");
            assert_eq!(of(byte, 9.9, true), "", "{sender} {byte}");
            // Without a falling edge there is nothing; 0x01 has one more.
            let next = if byte == 1 { torn } else { "" };
            assert_eq!([of(byte, 0.1, false), of(byte, 0.6, false)], [next, next], "{sender} {byte}");
        }
    }
}

/// A receiver that is switched off within a character that comes bit by bit drops it, and the next edge finds nobody.
#[test]
fn a_receiver_that_goes_early() {
    for (bits, whole) in [(4.3, ""), (9.2, ""), (9.8, "heard 55")] {
        let own = format!("100000baud, own: 100000baud, until: {}us", 1000.0 + 10.0 * bits);
        let harness = format!("a: BitTerminal(100000baud)\na.GND -- GND\nb: Serial({own})\nb.GND -- GND\na.TX -- b.RX\n");
        assert_eq!(of(&play("", &harness, "at 1ms send a \"UU\""), "b").join(", "), whole, "{bits}");
    }
}

const BUS: &str = "
        a: OneWire(1000000baud)
        b: OneWire(1000000baud)
        c: OneWire(1000000baud)
        a.GND -- GND
        b.GND -- GND
        c.GND -- GND";

#[test]
fn one_wire_for_all() {
    let wires = format!("{BUS}\na.DATA -- b.DATA -- c.DATA");
    let heard = play("", &wires, "at 1ms send a \"A\"\nat 2ms send b \"B\"");
    assert_eq!((of(&heard, "a"), of(&heard, "b"), of(&heard, "c")), {
        let one = |s: &str| vec![s.to_string()];
        (one("heard 42"), one("heard 41"), vec!["heard 41".to_string(), "heard 42".to_string()])
    });
    // Two at a time, the second in the middle of the first.
    let heard = play("", &wires, "at 1ms send a \"A\"\nat 1.004ms send b \"B\"");
    assert!(of(&heard, "c").iter().all(|n| n.contains("bad")), "{heard:?}");
    assert_eq!(of(&heard, "c").len(), 2);
}

/// Controllers `a`, `b`, `c` with their transceivers; `@bus` joins these.
fn can(settings: [&str; 3], bus: &str, story: &str) -> BTreeMap<String, Vec<String>> {
    let (mut board, mut harness) = (String::new(), String::new());
    for (n, s) in ["a", "b", "c"].iter().zip(settings) {
        board += &format!("t{n}: CanDriver\nt{n}.VCC -- VDD\nt{n}.GND -- GND\nt{n}.S -- s{n}: Res(1kohm) -- GND\n");
        harness += &format!("{n}: CanNode({s})\n{n}.GND -- GND\n{n}.TX -- t{n}.D\n{n}.RX -- t{n}.R\n");
    }
    play(&format!("{board}\n{bus}"), &harness, story)
}

const LINE: &str = "ta.H -- tb.H -- tc.H\nta.L -- tb.L -- tc.L\n";
const ENDS: &str = "ta.H -- r1: Res(100ohm) -- ta.L\ntc.H -- r2: Res(100ohm) -- tc.L\n";

#[test]
fn a_frame_is_heard_and_acknowledged() {
    let heard = can(["0x100", "0x200", "0x300"], &format!("{LINE}{ENDS}"), "at 1ms send a \"x\"");
    assert_eq!(of(&heard, "a"), ["sent 78"]);
    assert_eq!(of(&heard, "b"), ["heard 78 from 100"]);
    assert_eq!(of(&heard, "c"), ["heard 78 from 100"]);
    let us = frame_bits(0x100, false, &[0x78]) as f64;
    assert!((time(&heard["a"][0]) - 1000.0 - us).abs() < 0.001, "{heard:?} instead of {us}");
}

#[test]
fn the_lowest_identifier_goes_first() {
    let story = "at 1ms send c \"c\"\nat 1ms send b \"b\"\nat 1.02ms send a \"a\"";
    let heard = can(["0x100", "0x200", "0x300"], &format!("{LINE}{ENDS}"), story);
    // b and c begin together, a comes while the bus is taken and wins the next round.
    assert_eq!(of(&heard, "a")[0], "heard 62 from 200");
    assert_eq!(of(&heard, "b"), ["sent 62", "heard 61 from 100", "heard 63 from 300"]);
    assert_eq!(of(&heard, "c"), ["heard 62 from 200", "heard 61 from 100", "sent 63"]);
    // Frames follow each other after three bits.
    let bits = |id, byte| (frame_bits(id, false, &[byte]) + 3) as f64;
    let end = 1000.0 + bits(0x200, b'b') + bits(0x100, b'a') + bits(0x300, b'c') - 3.0;
    assert!((time(&heard["c"][2]) - end).abs() < 0.005, "{heard:?} instead of {end}");
}

#[test]
fn a_bus_with_faults() {
    let run = |bus: &str| can(["0x100", "0x200", "0x300"], bus, "at 1ms send a \"x\"");
    // Nobody else is there.
    let alone = run("ta.H -- r1: Res(47ohm) -- ta.L");
    assert_eq!(of(&alone, "a"), ["sent 78 unheard"]);
    // The wires of one node are swapped: it hears nothing, the other does.
    let swapped = run(&format!("ta.H -- tb.L -- tc.H\nta.L -- tb.H -- tc.L\n{ENDS}"));
    assert_eq!((of(&swapped, "a"), of(&swapped, "b").len(), of(&swapped, "c").len()), (vec!["sent 78".to_string()], 0, 1));
    // Without its resistors the pair does not return to rest within a bit.
    let open = run(LINE);
    assert_eq!(of(&open, "a"), ["sent 78 broken"], "{open:?}");
    // A short between the wires: the sender does not see its own bits.
    let short = run(&format!("{LINE}{ENDS}ta.H -- r3: Res(22ohm) -- ta.L\n"));
    assert_eq!((of(&short, "a"), of(&short, "b").len()), (vec!["sent 78 broken".to_string()], 0));
}

#[test]
fn a_node_with_another_rate_disturbs_all() {
    let bus = format!("{LINE}{ENDS}");
    let heard = can(["0x100", "0x200", "0x300, rate: 500kHz"], &bus, "at 1ms send a \"x\"");
    assert_eq!((of(&heard, "a"), of(&heard, "b")), (vec!["sent 78 broken".into()], vec!["heard 78 from 100 bad".into()]));
    // One that listens only, or has made too many errors, does not.
    for quiet in ["0x10", "0x20"] {
        let heard = can(["0x100", "0x200", &format!("0x300, rate: 500kHz, mode: {quiet}")], &bus, "at 1ms send a \"x\"");
        assert_eq!((of(&heard, "a"), of(&heard, "b")), (vec!["sent 78".into()], vec!["heard 78 from 100".into()]), "{quiet}");
    }
    // A node that knows only the frames of before destroys one of CAN FD.
    let fd = "0x100, mode: 4, fast: 5MHz, length: 48";
    let heard = can([fd, "0x200, mode: 4, fast: 5MHz", "0x300"], &bus, "at 1ms send a \"x\"");
    assert_eq!(of(&heard, "a"), ["sent 78 broken"]);
}

/// Bits of a classic frame from its start to the end of its end, counted another way than in
/// rt/talk.c: the frame is a text of bits, its checksum the remainder of a long division, and
/// stuffing goes over the text.
fn frame_bits(id: u32, extended: bool, data: &[u8]) -> usize {
    let mut b = String::from("0");
    if extended {
        b += &format!("{:011b}11{:018b}000", id >> 18, id & 0x3ffff);
    } else {
        b += &format!("{id:011b}000");
    }
    b += &format!("{:04b}", data.len());
    b.extend(data.iter().map(|d| format!("{d:08b}")));
    let mut rest: Vec<u8> = b.bytes().map(|c| c - b'0').chain([0; 15]).collect();
    // x^15 + x^14 + x^10 + x^8 + x^7 + x^4 + x^3 + 1
    let poly = [1, 1, 0, 0, 0, 1, 0, 1, 1, 0, 0, 1, 1, 0, 0, 1];
    for i in 0..b.len() {
        if rest[i] == 1 {
            for (k, p) in poly.iter().enumerate() {
                rest[i + k] ^= p;
            }
        }
    }
    b.extend(rest[b.len()..].iter().map(|r| r.to_string()));
    let mut out = String::new();
    for c in b.chars() {
        out.push(c);
        let run = out.chars().rev().take_while(|x| *x == c).count();
        if run == 5 {
            out.push(if c == '0' { '1' } else { '0' });
        }
    }
    // Delimiter, acknowledge, delimiter, end.
    out.len() + 3 + 7
}

#[test]
fn frames_have_the_lengths_of_the_standard() {
    // Limits for eight bytes with the three bits behind: 111 without stuffing, 135 at worst.
    for (letter, byte) in [("x", 0x78), ("U", 0x55), ("?", 0x3f), ("@", 0x40)] {
        let id = 0x078;
        for length in [0, 1, 8] {
            let node = format!("{id}, length: {length}");
            let story = format!("at 1ms send a \"{letter}\"");
            let heard = can([&node, "0x200", "0x300"], &format!("{LINE}{ENDS}"), &story);
            let bits = frame_bits(id, false, &vec![byte; length]);
            assert!((47 + 8 * length - 3..=47 + 8 * length + 24 - 3).contains(&bits));
            let off = time(&heard["a"][0]) - 1000.0 - bits as f64;
            assert!(off.abs() < 0.001, "{length} bytes: {heard:?} instead of {bits}");
        }
    }
}

/// What `nihilo check` counts for a frame of CAN FD is the longest that one here can take.
#[test]
fn no_frame_is_longer_than_the_checks_count() {
    for letter in ["x", "U", "?", "@", "p"] {
        for (length, fast) in [(8, 5e6), (16, 5e6), (20, 2e6), (64, 5e6)] {
            let node = |id: &str| format!("{id}, mode: 4, fast: {}MHz", fast / 1e6);
            let story = format!("at 1ms send a \"{letter}\"");
            let first = format!("{}, length: {length}", node("0x078"));
            let heard = can([&first, &node("0x200"), &node("0x300")], &format!("{LINE}{ENDS}"), &story);
            assert!(heard["a"][0].contains("sent"), "{heard:?}");
            // The checks count the three bits after it as well.
            let (took, most) = (time(&heard["a"][0]) - 1000.0 + 3.0, nihilo_ir::machine::can_seconds(length, 1e6, Some(fast)) * 1e6);
            // At the most four bits are stuffed before the rate changes and one for every four of the rest.
            let least = most - 4.0 - (2 * length + 1) as f64 / (fast / 1e6);
            assert!((least - 0.001..=most + 0.001).contains(&took), "{letter} {length}: {took} us of {least} to {most}");
        }
    }
}

/// TIA-485 allows 32 receivers on a pair, and those of today as many as 256. All of them hear a character, and so do those that the last one of
/// a first pair passes it on to.
#[test]
fn a_pair_may_have_any_number_of_receivers() {
    let mut board = String::from("t0.A -- end: Res(120ohm) -- t0.B\nu0.A -- far: Res(120ohm) -- u0.B\n");
    let mut harness = String::from("a: Serial(1000000baud)\na.GND -- GND\na.TX -- t0.D\n");
    for (pair, count) in [("t", 40), ("u", 30)] {
        for i in 0..count {
            let (n, level) = (format!("{pair}{i}"), if i == 0 { "VDD" } else { "GND" });
            board += &format!("{n}: PairDriver\n{n}.VCC -- VDD\n{n}.GND -- GND\n{n}.NRE -- GND\n{n}.DE -- {level}\n");
            if i > 0 {
                board += &format!("{pair}0.A -- {n}.A\n{pair}0.B -- {n}.B\n");
                harness += &format!("s{n}: Serial(1000000baud)\ns{n}.GND -- GND\ns{n}.RX -- {n}.R\n");
            }
        }
    }
    let heard = play(&(board + "t39.R -- u0.D\n"), &harness, "at 1ms send a \"U\"");
    let deaf = |(pair, count): (&str, usize)| {
        let names = (1..count).map(|i| format!("s{pair}{i}"));
        names.filter(|n| of(&heard, n) != ["heard 55"]).collect::<Vec<_>>()
    };
    assert_eq!([("t", 40), ("u", 30)].map(deaf), [Vec::<String>::new(), Vec::new()]);
}

/// Masters `a` and `b`, listener `c` on a pair of RS-485; `de` says whose driver is on.
fn pair(de: [bool; 3], bus: &str, story: &str) -> BTreeMap<String, Vec<String>> {
    pair_of("PairDriver", de, bus, story)
}
fn pair_of(driver: &str, de: [bool; 3], bus: &str, story: &str) -> BTreeMap<String, Vec<String>> {
    let (mut board, mut harness) = (String::new(), String::new());
    for (n, on) in ["a", "b", "c"].iter().zip(de) {
        let level = if on { "VDD" } else { "GND" };
        board += &format!("t{n}: {driver}\nt{n}.VCC -- VDD\nt{n}.GND -- GND\nt{n}.NRE -- GND\nt{n}.DE -- {level}\n");
        harness += &format!("{n}: Serial(1000000baud)\n{n}.GND -- GND\n{n}.TX -- t{n}.D\n{n}.RX -- t{n}.R\n");
    }
    play(&format!("{board}\n{bus}"), &harness, story)
}

#[test]
fn a_pair_carries_characters() {
    let line = "ta.A -- tb.A -- tc.A\nta.B -- tb.B -- tc.B\nta.A -- r1: Res(100ohm) -- ta.B\ntc.A -- r2: Res(100ohm) -- tc.B\n";
    let story = "at 1ms send a \"A\"";
    let heard = pair([true, false, false], line, story);
    for n in ["a", "b", "c"] {
        // The sender hears itself, because its receiver is on.
        assert_eq!(of(&heard, n), ["heard 41"], "{n}");
    }
    // The driver is off.
    let quiet = pair([false, false, false], line, story);
    assert!(quiet.is_empty(), "{quiet:?}");
    // Two drivers are on: the one at rest holds the line against the other.
    let fight = pair([true, true, false], line, story);
    assert_ne!(of(&fight, "c"), ["heard 41"], "{fight:?}");
    // Swapped wires turn every bit over.
    let swapped = line.replace("-- tb.A --", "-- tb.B --").replace("ta.B -- tb.B", "ta.B -- tb.A");
    let heard = pair([true, false, false], &swapped, story);
    assert_eq!(of(&heard, "c"), ["heard 41"]);
    assert_ne!(of(&heard, "b"), ["heard 41"], "{heard:?}");
}

/// A driver whose own switches hold the pair at rest does not stand in the way of its characters, those of
/// another one do.
#[test]
fn a_pair_that_has_its_voltage() {
    let line = "net LA\nnet LB\nta.A -- LA\ntb.A -- LA\ntc.A -- LA\nta.B -- LB\ntb.B -- LB\ntc.B -- LB\nLA -- r1: Res(100ohm) -- LB\nLA -- r2: Res(100ohm) -- LB\n";
    // 5 V over 18, 50 and 18 ohm; the driver is on from the start.
    let story =
        "at 1ms send a \"A~\"\nexpect volts LA 3.93V..3.98V from 500us to 900us\nexpect volts LB 1.02V..1.07V from 500us to 900us\n";
    let heard = pair_of("StagedDriver", [true, false, false], line, story);
    for n in ["a", "b", "c"] {
        assert_eq!(of(&heard, n), ["heard 41", "heard 7e"], "{n}: {heard:?}");
    }
    let fight = pair_of("StagedDriver", [true, true, false], line, "at 1ms send a \"A\"");
    assert_ne!(of(&fight, "c"), ["heard 41"], "{fight:?}");
}

/// What a part keeps in a flash is there when its supply comes back.
#[test]
fn a_part_that_keeps_something() {
    let story = "at 10ms set power.volts 0V\nat 100ms set power.volts 5V\nat 200ms set power.volts 0V\nat 300ms set power.volts 5V";
    let heard = play("", "x: Diary\nx.VCC -- VDD\nx.GND -- GND\n", story);
    assert_eq!(heard["x"], ["on 1 1", "on 2 1", "on 3 1"]);
}

/// A driver whose output stage is in the circuit does not hold the line at rest against its own message;
/// another that is on does.
#[test]
fn a_driver_does_not_fight_itself() {
    let line = "ta.A -- tb.A -- tc.A\nta.B -- tb.B -- tc.B\nta.A -- r1: Res(100ohm) -- ta.B\ntc.A -- r2: Res(100ohm) -- tc.B\n";
    let story = "at 1ms send a \"A\"";
    let heard = pair_of("PairStages", [true, false, false], line, story);
    for n in ["a", "b", "c"] {
        assert_eq!(of(&heard, n), ["heard 41"], "{n}");
    }
    let fight = pair_of("PairStages", [true, true, false], line, story);
    assert_ne!(of(&fight, "c"), ["heard 41"], "{fight:?}");
}

fn spi(host: &str, part: &str, wires: &str, text: &str) -> BTreeMap<String, Vec<String>> {
    let parts = format!("h: SpiHost({host})\nh.GND -- GND\nt: SpiPart({part})\nt.GND -- GND\n");
    play("", &format!("{parts}{wires}"), &format!("at 1ms send h \"{text}\""))
}

const FOUR: &str = "h.SCK -- t.SCK\nh.MOSI -- t.MOSI\nh.MISO -- t.MISO\nh.CS -- t.CS\n";

#[test]
fn words_go_both_ways() {
    let heard = spi("1MHz", "8", FOUR, "abc");
    assert_eq!(of(&heard, "t"), ["word 61", "word 62", "word 63", "let go"]);
    assert_eq!(of(&heard, "h"), ["got a5", "got 61", "got 62"]);
    assert_eq!(time(&heard["h"][0]), 1009.0);
    assert_eq!(time(&heard["h"][2]), 1025.0);
    // Two words of the controller are one of the part, and the other way round.
    let heard = spi("1MHz", "16", FOUR, "abcd");
    assert_eq!(of(&heard, "t"), ["word 6162", "word 6364", "let go"]);
    assert_eq!(of(&heard, "h"), ["got a5", "got a5", "got 61", "got 62"]);
    let heard = spi("1MHz, bits: 16", "8", FOUR, "abcd");
    assert_eq!(of(&heard, "t"), ["word 61", "word 62", "word 63", "word 64", "let go"]);
    assert_eq!(of(&heard, "h"), ["got a561", "got 6263"]);
}

/// A model that reads the edges of the clock, as those of bought parts do, understands words too.
#[test]
fn words_reach_parts_that_read_edges() {
    let by_edges = |host: &str, part: &str, more: &str, text: &str| {
        let parts = format!("h: SpiHost({host})\nh.GND -- GND\nt: SpiEdges({part})\nt.GND -- GND\n");
        let wires = FOUR.replace("t.CS", "t.NSS");
        play("", &format!("{parts}{wires}{more}"), &format!("at 1ms send h \"{text}\""))
    };
    // Phase and polarity.
    for mode in [0, 2, 4, 6] {
        let heard = by_edges(&format!("1MHz, mode: {mode}"), &format!("mode: {mode}"), "", "abc");
        assert_eq!(of(&heard, "t"), ["word 61", "word 62", "word 63"], "mode {mode}: {heard:?}");
        assert_eq!(of(&heard, "h"), ["got a5", "got 61", "got 62"], "mode {mode}: {heard:?}");
        // The word begins at 1001 us. Its last bit is read half a bit before the end, or with it.
        let read = if mode & 2 == 0 { 1008.5 } else { 1009.0 };
        assert!((time(&heard["t"][0]) - read).abs() < 0.02, "mode {mode}: {heard:?}");
        assert_eq!(time(&heard["h"][2]), 1025.0);
    }
    let heard = by_edges("10MHz, bits: 16", "bits: 16", "", "abcd");
    assert_eq!(of(&heard, "t"), ["word 6162", "word 6364"]);
    assert_eq!(of(&heard, "h"), ["got a5a5", "got 6162"]);
    // The wrong phase does what it does in reality.
    let heard = by_edges("1MHz, mode: 2", "", "", "a");
    assert_ne!(of(&heard, "t"), ["word 61"], "{heard:?}");
    // Another part on the bus, which answers with messages and is selected as well.
    let more = "u: SpiPart\nu.GND -- GND\nh.SCK -- u.SCK\nh.MOSI -- u.MOSI\n";
    let heard = by_edges("1MHz", "", &format!("{more}h.CS -- u.CS\n"), "ab");
    assert_eq!(of(&heard, "u"), ["word 61", "word 62", "let go"], "{heard:?}");
    assert_eq!(of(&heard, "t"), ["word 61", "word 62"], "{heard:?}");
}

/// `exact` has edges on the wire always. Who takes words gets them once all the same.
#[test]
fn words_are_not_heard_twice() {
    let parts = |t: &str| format!("h: SpiHost(1MHz)\nh.GND -- GND\nt: {t}\nt.GND -- GND\n{FOUR}");
    let (d, image) = build("", &parts("SpiBoth"), "at 1ms send h \"ab\"");
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let heard = notes(&run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap());
        assert_eq!(heard["t"], ["word 61", "word 62"], "{heard:?}");
        assert_eq!(of(&heard, "h"), ["got 5a", "got 5a"], "{heard:?}");
    }
    // Neither one nor the other: told, once.
    let heard = play("", &parts("SpiMute"), "at 1ms send h \"ab\"");
    assert_eq!(heard["t"], ["FAULT is selected, but its model takes neither words over SPI nor the edges of the clock"]);
}

/// A controller that pulls cs low and begins in the same moment: the part is selected a little later.
#[test]
fn a_word_begins_together_with_cs() {
    let parts = "h: SpiHost(1MHz, lead: 0)\nh.GND -- GND\nt: SpiPart\nt.GND -- GND\nh.MISO -- LOW\n";
    let (d, image) = build("net LOW\nLOW -- low: Res(1k) -- GND", &format!("{parts}{FOUR}"), "at 1ms send h \"a\"");
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let heard = notes(&run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap());
        assert_eq!(heard["t"][0], "word 61 at 1008.000 us", "{fidelity:?}: {heard:?}");
        assert_eq!(of(&heard, "h"), ["got a5"], "{fidelity:?}: {heard:?}");
    }
}

/// A target whose answer needs a time after each word, zeros until then: the controller reads ones from the first bit on
/// that begins after it. The times of its words hold also when two of them are one of the controller.
#[test]
fn an_answer_that_needs_a_time() {
    let answers = |host: &str, late: &str, text: &str| {
        let heard = spi(host, &format!("8, late: {late}"), FOUR, text);
        // What it says first belongs to the moment when the supply comes.
        (of(&heard, "h").iter().map(|s| s.to_string()).collect::<Vec<_>>(), heard["t"][1..].to_vec())
    };
    // Selected at 1000 us, and the first bit begins at 1001 us; the second word begins without a pause.
    let (read, words) = answers("1MHz", "2.9us", "ab");
    assert_eq!(read, ["got 3f", "got 1f"]);
    assert!(words[0].starts_with("from 1000.001 to 1000.001, bits of 0"), "{words:?}");
    assert!(words[1].starts_with("from 1001.000 to 1009.000, bits of 1000000"), "{words:?}");
    let (read, words) = answers("1MHz, bits: 16", "4us", "ab");
    assert_eq!(read, ["got 0f0f"]);
    assert!(words[1].starts_with("from 1001.000 to 1009.000, bits of 1000000"), "{words:?}");
    assert!(words[2].starts_with("from 1009.000 to 1017.000, bits of 1000000"), "{words:?}");
}

#[test]
fn spi_with_faults() {
    let swapped = "h.SCK -- t.SCK\nh.MOSI -- t.MISO\nh.MISO -- t.MOSI\nh.CS -- t.CS\n";
    let heard = spi("1MHz", "8", swapped, "a");
    assert_ne!(of(&heard, "t").first().map(String::as_str), Some("word 61"), "{heard:?}");
    assert_ne!(of(&heard, "h"), ["got a5"], "{heard:?}");
    // Never selected.
    let heard = spi("1MHz", "8", &FOUR.replace("h.CS -- t.CS", "h.CS -- r: Res(1Mohm) -- GND"), "a");
    assert!(of(&heard, "t").is_empty(), "{heard:?}");
    // The other edge of the clock; too fast; let go in the middle of a word.
    let heard = spi("1MHz, mode: 2", "8", FOUR, "a");
    assert!(heard["t"][0].starts_with("FAULT the controller uses SPI mode 1; this part is in mode 0"), "{heard:?}");
    assert_ne!(of(&heard, "t")[1], "word 61");
    let heard = spi("20MHz", "8", FOUR, "a");
    assert!(heard["t"][0].starts_with("FAULT the clock runs at 20000 kHz"), "{heard:?}");
    let heard = spi("1MHz", "16", FOUR, "a");
    assert!(heard["t"].iter().any(|n| n == "FAULT cs goes high after 8 of the 16 bits of a word"), "{heard:?}");
}

const SOUND: &str = "h.BCK -- t.BCK\nh.WS -- t.WS\nh.PLAY -- t.PLAY\nh.RECORD -- t.RECORD\n";

fn sound(host: &str, part: &str, wires: &str, text: &str) -> BTreeMap<String, Vec<String>> {
    let parts = format!("h: SoundHost({host})\nh.GND -- GND\nt: SoundPart({part})\nt.GND -- GND\n");
    play("", &format!("{parts}{wires}"), &format!("at 1ms send h \"{text}\""))
}

/// Letters are 0x61, 0x62, 0x63; the right channel has what they lack to 0xff.
#[test]
fn sound_goes_both_ways() {
    let heard = sound("", "", SOUND, "abc");
    assert_eq!(of(&heard, "t"), ["frame 61000100 9e000000 of 32", "frame 62000100 9d000000 of 32", "frame 63000100 9c000000 of 32"]);
    // Nobody drives the first one, and the wire is pulled down.
    assert_eq!(of(&heard, "h"), ["got 00000000 00000000", "got 9efffeff 61ffffff", "got 9dfffeff 62ffffff"]);
    assert_eq!([time(&heard["h"][0]), time(&heard["t"][2])], [1020.0, 1060.0]);
    // Of 16 bits the rest is not on the wire.
    let heard = sound("bits: 16", "", SOUND, "ab");
    assert_eq!(of(&heard, "t"), ["frame 61000000 9e000000 of 16", "frame 62000000 9d000000 of 16"]);
    assert_eq!(of(&heard, "h")[1], "got 9eff0000 61ff0000");
}

/// Two microphones on one wire, one for each channel, and two that are both the left one.
#[test]
fn two_share_a_wire_of_sound() {
    let two = |a: &str, b: &str| {
        let parts = format!("t: SoundPart(channels: {a})\nt.GND -- GND\nu: SoundPart(channels: {b})\nu.GND -- GND\n");
        play("", &format!("h: SoundHost\nh.GND -- GND\n{parts}{SOUND}{}", SOUND.replace("t.", "u.")), "at 1ms send h \"ab\"")
    };
    let heard = two("1", "2");
    assert_eq!(of(&heard, "h")[1], "got 9efffeff 61ffffff");
    assert!(heard.values().flatten().all(|n| !n.starts_with("FAULT")), "{heard:?}");
    let heard = two("1", "1");
    assert_eq!(of(&heard, "h")[1], "got 9efffeff 00000000");
    assert!(heard.values().flatten().any(|n| n.starts_with("FAULT puts sound on a wire on which another")), "{heard:?}");
}

#[test]
fn sound_with_faults() {
    // Without the word select or the clock nobody knows a frame.
    for wire in ["h.WS -- t.WS\n", "h.BCK -- t.BCK\n"] {
        assert!(of(&sound("", "", &SOUND.replace(wire, ""), "ab"), "t").is_empty(), "{wire}");
    }
    // Without data the level of the wire counts.
    let heard = sound("", "", &SOUND.replace("h.PLAY -- t.PLAY", "t.PLAY -- r: Res(10k) -- VDD"), "a");
    assert_eq!(of(&heard, "t"), ["frame ffffffff ffffffff of 32"]);
    let heard = sound("", "", &SOUND.replace("h.PLAY -- t.PLAY", "t.PLAY -- r: Res(10ohm) -- GND"), "a");
    assert_eq!(of(&heard, "t"), ["frame 00000000 00000000 of 32"]);
    let heard = sound("frames: 100kHz", "", SOUND, "a");
    assert!(heard["t"][0].starts_with("FAULT the clock runs at 6400 kHz"), "{heard:?}");
}

/// Somebody who reads the wires as Philips' specification of I2S says finds the same numbers.
#[test]
fn sound_reaches_parts_that_read_edges() {
    for bits in [16, 24, 32] {
        let parts = format!("h: SoundHost(bits: {bits})\nh.GND -- GND\nt: SoundEdges\nt.GND -- GND\n");
        let wires = SOUND.replace("h.RECORD -- t.RECORD\n", "");
        let heard = play("", &format!("{parts}{wires}"), "at 1ms send h \"abc\"");
        let digits = |x: &str| x[..bits / 4].to_string();
        let left = format!("left {}", digits("62000100"));
        let right = [format!("right {}", digits("9e000000")), format!("right {}", digits("9d000000"))];
        let at = of(&heard, "t");
        assert!(at.contains(&left) && at.contains(&right[0]) && at.contains(&right[1]), "{bits}: {heard:?}");
    }
}

#[test]
fn pulses_are_a_message_or_edges() {
    let parts = "p: Pulser\np.GND -- GND\nf: Follower\nf.GND -- GND\n";
    let story = "at 1ms set p.duty 0.25\nat 1.51ms set p.duty 0.5\nat 1.8ms set p.hertz 0Hz";
    let told = play("", &format!("{parts}p.OUT -- r: Res(100ohm) -- f.IN"), &story.replace("0Hz", "0"));
    assert_eq!(
        told["f"],
        [
            "20000.0 Hz 0.2500 from 1000.000 at 1000.000 us",
            "20000.0 Hz 0.5000 from 1550.000 at 1550.000 us",
            "0.0 Hz 0.0000 from 1800.000 at 1800.000 us"
        ]
    );
    // Who has edges of its own that are better asks before.
    assert!(told["p"].iter().all(|n| n == "will be told"), "{:?}", told["p"]);
    // Somebody listens who does not know messages.
    let wires = format!("{parts}w: Watcher\nw.GND -- GND\np.OUT -- f.IN -- w.IN");
    let seen = play("", &wires, &story.replace("0Hz", "0"));
    assert_eq!(seen["f"], seen["w"]);
    assert!(seen["p"].iter().all(|n| n == "will be seen"), "{:?}", seen["p"]);
    let w: Vec<f64> = seen["w"].iter().map(|n| time(n)).collect();
    // In the middle of 50 us: from 18.75 to 31.25 us. The new duty counts from the next period on.
    for (i, at) in [1018.75, 1031.25, 1068.75, 1081.25].iter().enumerate() {
        assert!((w[i] - at).abs() < 0.01, "{w:?}");
    }
    let high = |from: f64| w.iter().find(|t| **t > from).copied().unwrap();
    assert!((high(1525.0) - 1531.25).abs() < 0.01 && (high(1540.0) - 1562.5).abs() < 0.01, "{w:?}");
}

/// The clock at an output that a board does not use is most of what there would be to compute. Whoever looks at it, with
/// `expect`, a curve or a promise, sees every edge.
#[test]
fn pulses_that_nobody_hears_cost_nothing() {
    let parts = "p: Pulser\np.GND -- GND\np.OUT -- WAVE";
    let story = "at 1ms { set p.hertz 1000000; set p.duty 0.5 }";
    let run = |promise: &str, look: &str, curve: bool, fidelity: Fidelity| {
        let (d, image) = build(&format!("net WAVE\n{promise}"), parts, &format!("{story}\n{look}"));
        let sc = Scenario { duration: 3e-3, ..d.scenarios[0].clone() };
        let net = d.nets.iter().position(|n| n.name == "WAVE").unwrap();
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let options = RunOptions { waves: if curve { vec![net] } else { Vec::new() }, frames_every: None, ..RunOptions::default() };
        s.begin(&d, &sc, &options).unwrap();
        s.run_until(2e-3).unwrap();
        s.reset_stats().unwrap();
        s.run_until(3e-3).unwrap();
        let r = s.finish().unwrap();
        assert!(r.passed, "{:?}", r.checks);
        let n = &r.nodes[0].nets[net];
        (s.pace().unwrap(), n.max_volts, n.avg_volts)
    };
    let (quiet, high, _) = run("", "", false, Fidelity::Fast);
    assert_eq!(high, 0.0);
    let looks = [
        ("safety { volts WAVE -20mV..3.4V }", "", false, Fidelity::Fast),
        ("", "expect volts WAVE -20mV..3.4V from 2ms to 3ms", false, Fidelity::Fast),
        ("", "", true, Fidelity::Fast),
        ("", "", false, Fidelity::Exact),
    ];
    for (promise, look, curve, fidelity) in looks {
        let (pace, high, mean) = run(promise, look, curve, fidelity);
        println!("{promise}{look} {curve} {fidelity:?}: {pace:.3e} a second instead of {quiet:.3e}, {high:.3} V, {mean:.3} V on the mean");
        assert!((high - 3.3).abs() < 0.01 && (mean - 1.65).abs() < 0.02, "{promise}{look}: {high} V, {mean} V");
        assert!(quiet < pace / 20.0, "{promise}{look}: {quiet} and {pace}");
    }
}

/// Pulses that go as a message end for who hears them when their wire is held at ground or breaks, and come again after
/// that. A switch in the wire is a wire, and one that is open leads nowhere.
#[test]
fn pulses_end_with_their_wire() {
    wire_of_pulses(false);
    wire_of_pulses(true);
}

fn wire_of_pulses(switches: bool) {
    let parts = "p: Pulser\np.GND -- GND\np.OUT -- FROM\nl: Link\nl.A -- FROM\nl.B -- MID\nf: Follower\nf.GND -- GND\nf.IN -- TO
        off: Link\noff.A -- FROM\noff.B -- FAR\ne: Follower\ne.GND -- GND\ne.IN -- FAR";
    let plain = "p: Pulser\np.GND -- GND\np.OUT -- MID\nf: Follower\nf.GND -- GND\nf.IN -- TO";
    let board =
        "net FROM\nnet MID\nnet TO\nnet FAR\nr: Res(100ohm)\nr.A -- MID\nr.B -- TO\npull: Res(10kohm)\npull.A -- FAR\npull.B -- GND";
    let story = "at 1ms { set p.hertz 1000000; set p.duty 0.5 }";
    let (d, image) = match switches {
        true => build(board, parts, &format!("at 0ms set off.closed 0\n{story}")),
        false => build("net MID\nnet TO\nr: Res(100ohm)\nr.A -- MID\nr.B -- TO", plain, story),
    };
    let (r, to, mid) = (d.part_by_path("r").unwrap(), "TO", "MID");
    let net = |name: &str| d.nets.iter().position(|n| n.name == name).unwrap();
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    s.begin(&d, &d.scenarios[0], &RunOptions::default()).unwrap();
    s.run_until(2e-3).unwrap();
    let last = |s: &mut Session, part: &str| {
        let log = s.report().unwrap()[0].log.clone();
        log.iter().rev().find(|l| l.part == part).map_or(String::new(), |l| l.text.split(" from ").next().unwrap().to_string())
    };
    let (runs, rests) = ("1000000.0 Hz 0.5000", "0.0 Hz 0.0000");
    assert_eq!(last(&mut s, "f"), runs);
    assert_eq!(last(&mut s, "e"), "");
    let link = |s: &mut Session, name: &str, closed: bool| {
        let part = d.part_by_path(name).unwrap();
        s.act(None, &Action::Set { part, stimulus: "closed".into(), value: f64::from(closed), over: 0.0 }).unwrap();
    };
    let ground = Injection::Source { volts: 0.0, ohms: 0.01 };
    type Act<'a> = Box<dyn Fn(&mut Session, bool) + 'a>;
    let faults: [(&str, Act); 4] = [
        ("held behind the resistor", Box::new(|s, on| s.inject(None, net(to), if on { ground } else { Injection::None }).unwrap())),
        ("held before it", Box::new(|s, on| s.inject(None, net(mid), if on { ground } else { Injection::None }).unwrap())),
        ("resistor torn", Box::new(|s, on| s.param(None, r, "r", "ohms", if on { 1e12 } else { 100.0 }).unwrap())),
        ("wire off", Box::new(|s, on| link(s, "l", !on))),
    ];
    let mut t = 2e-3;
    for (what, act) in &faults[..if switches { 4 } else { 3 }] {
        for (on, heard) in [(true, rests), (false, runs)] {
            act(&mut s, on);
            t += 1e-4;
            s.run_until(t).unwrap();
            assert_eq!(last(&mut s, "f"), heard, "{what}: {on}");
            assert_eq!(last(&mut s, "e"), "", "{what}");
        }
    }
    if !switches {
        return;
    }
    // Who comes to the wire hears them too.
    link(&mut s, "off", true);
    s.run_until(t + 1e-4).unwrap();
    assert_eq!((last(&mut s, "e").as_str(), last(&mut s, "f").as_str()), (runs, runs));
    link(&mut s, "off", false);
    s.run_until(t + 2e-4).unwrap();
    assert_eq!((last(&mut s, "e").as_str(), last(&mut s, "f").as_str()), (rests, runs));
}

/// The opposite of pulses, for the lower switch: the pause lies in the middle.
#[test]
fn pulses_around_the_middle() {
    let wires = "p: Pulser\np.GND -- GND\nf: Follower\nf.GND -- GND\np.OUT -- f.IN\n";
    // What is set at 0 s is heard: without a frequency there are no pulses yet, and the first period begins at 1 ms.
    let story = "at 0ms set p.hertz 0\nat 0ms set p.around 1\nat 0.5ms set p.duty 0.25\nat 1ms set p.hertz 20000\n\
                 at 1.21ms set p.around 0\nat 1.27ms set p.hertz 0";
    let told = play("", wires, story);
    let first = "20000.0 Hz 0.2500 around from 1000.000 at 1000.000 us";
    assert_eq!(told["f"][0], first);
    assert_eq!(told["f"][1], "20000.0 Hz 0.2500 from 1250.000 at 1250.000 us");
    // High for 6.25 us at each end of 50 us, then for 12.5 us in the middle.
    let story = story.replace("1.27ms set p.hertz 0", "1.29ms set p.hertz 0") + "\nat 0ms set f.edges 1";
    let seen = play("", wires, &story);
    assert_eq!(seen["f"][..2], [first, "0.0 Hz 0.0000 around from 1000.000 at 1000.000 us"]);
    let edges: Vec<f64> = seen["f"][2..].iter().map(|n| time(n)).collect();
    let ends = (0..5).flat_map(|i| [1000.0 + 50.0 * i as f64 + 6.25, 1000.0 + 50.0 * i as f64 + 43.75]);
    let expected: Vec<f64> = std::iter::once(1000.0).chain(ends).chain([1250.0, 1268.75, 1281.25]).collect();
    assert_eq!(edges.len(), expected.len(), "{:?}", seen["f"]);
    assert!(edges.iter().zip(&expected).all(|(a, b)| (a - b).abs() < 0.01), "{edges:?}");
}

/// Who hears pulses may change its mind. From then on it has the edges, those of the period that runs, too, and it is asked when the next
/// one begins.
#[test]
fn pulses_become_edges_and_messages_again() {
    let wires = "p: Pulser\np.GND -- GND\nf: Follower\nf.GND -- GND\np.OUT -- f.IN\n";
    let story = "at 1ms set p.duty 0.5\nat 1.01ms set f.edges 1\nat 1.12ms set f.edges 0\nat 1.3ms set f.edges 0";
    let heard = play("", wires, story);
    let told = |hertz: &str, duty: &str, from: &str, at: &str| format!("{hertz} Hz {duty} from {from} at {at} us");
    let words: Vec<&String> = heard["f"].iter().filter(|n| n.contains("Hz")).collect();
    let expected = [
        told("20000.0", "0.5000", "1000.000", "1000.000"),
        told("0.0", "0.0000", "1000.000", "1010.000"),
        told("20000.0", "0.5000", "1050.000", "1050.000"),
        told("0.0", "0.0000", "1050.000", "1050.000"),
        told("20000.0", "0.5000", "1150.000", "1150.000"),
        told("0.0", "0.0000", "1150.000", "1300.000"),
        told("20000.0", "0.5000", "1350.000", "1350.000"),
    ];
    assert_eq!(words, expected.iter().collect::<Vec<_>>());
    let edges: Vec<f64> = heard["f"].iter().filter(|n| !n.contains("Hz")).map(|n| time(n)).collect();
    // High from 12.5 us to 37.5 us of each period of 50 us.
    let expected = [1012.5, 1037.5, 1062.5, 1087.5, 1112.5, 1137.5, 1312.5, 1337.5];
    assert!(edges.len() == expected.len() && edges.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.01), "{edges:?}");
}

/// Whoever is switched on while pulses come hears of them, and in `exact` nobody does.
#[test]
fn pulses_are_told_to_latecomers_and_shown_in_exact() {
    let harness = "p: Pulser\np.GND -- GND\nf: FedFollower\nf.GND -- GND\nf.VCC -- LATE\np.OUT -- f.IN\nlate: BenchSupply\nlate.P -- LATE\nlate.N -- GND\n";
    let story = "at 0ms set late.volts 0V\nat 1ms set p.duty 0.5\nat 2.01ms set late.volts 5V\nat 3ms set p.hertz 0";
    let (d, image) = build("net LATE 5V", harness, story);
    let heard = |fidelity| {
        let options = SessionOptions { fidelity, nodes: 1, chain: None };
        let mut s = Session::start(&image, &d, &options).unwrap();
        let mut all = notes(&run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap());
        let will = if fidelity == Fidelity::Fast { "will be told" } else { "will be seen" };
        assert!(all["p"].iter().all(|n| n == will), "{:?}", all["p"]);
        all.remove("f").unwrap()
    };
    let fast = heard(Fidelity::Fast);
    assert_eq!(fast.len(), 2, "{fast:?}");
    let late = time(&fast[0]);
    assert!(fast[0].starts_with("20000.0 Hz 0.5000") && late > 2010.0 && late < 2200.0 && late % 50.0 == 0.0, "{fast:?}");
    let exact = heard(Fidelity::Exact);
    assert!(exact.len() > 30 && exact.iter().all(|n| !n.contains("Hz")), "{exact:?}");
}

/// What motor `m` says at each look: angle, speed, amps of resistor, coil and diode.
fn looks(settings: &str, wires: &str, story: &str) -> Vec<Vec<f64>> {
    let heard = play("", &format!("m: Motor({settings})\nm.GND -- GND\n{wires}"), story);
    let numbers = |n: &String| n.split(' ').filter_map(|w| w.parse().ok()).collect();
    heard["m"].iter().map(numbers).collect()
}

fn close(a: f64, b: f64, to: f64) {
    assert!((a - b).abs() <= to * b.abs().max(1e-6), "{a} instead of {b}");
}

/// Against the solutions of J dw/dt = T - Td sign(w) - b w in the books.
#[test]
fn a_shaft_turns_as_the_formulas_say() {
    let look = |at: &str| format!("\nat {at} set m.look {}", at.trim_end_matches(char::is_alphabetic));
    // 0.02 N m on 0.001 kg m2 for 10 ms: 0.2 rad/s and 1 mrad, and on it rolls.
    let story = format!("at 1ms set m.torque 0.02\nat 11ms set m.torque 0{}{}", look("11.0001ms"), look("21ms"));
    let l = looks("", "", &story);
    close(l[0][1], 0.2, 1e-9);
    close(l[0][0], 0.001 + 0.2 * 1e-7, 1e-9);
    close(l[1][0], 0.001 + 0.2 * 0.01, 1e-9);
    // Dry friction: under it nothing moves; over it the rest accelerates, and without a motor the
    // shaft stands after J w / Td, having turned J w^2 / 2 Td.
    let story = format!(
        "at 1ms set m.torque 0.004{}\nat 3ms set m.torque 0.025\nat 13ms set m.torque 0{}{}{}",
        look("2ms"),
        look("13.0001ms"),
        look("33ms"),
        look("99ms")
    );
    let l = looks("dry: 0.005", "", &story);
    assert_eq!((l[0][0], l[0][1]), (0.0, 0.0));
    close(l[1][1], 0.2 - 0.005 / 0.001 * 1e-7, 1e-9);
    close(l[2][1], 0.2 - 0.005 / 0.001 * 0.02, 1e-9);
    assert_eq!(l[3][1], 0.0);
    close(l[3][0], 0.001 + 0.001 * 0.2 * 0.2 / (2.0 * 0.005), 1e-9);
    // Viscous friction: w = T / b (1 - exp(-t b / J)).
    let story = format!("at 1ms set m.torque 0.02{}{}", look("6ms"), look("99ms"));
    let l = looks("viscous: 0.1", "", &story);
    let (last, slow) = (0.02 / 0.1, 0.001 / 0.1);
    for (l, t) in l.iter().zip([0.005_f64, 0.098]) {
        let left = (-t / slow).exp();
        close(l[1], last * (1.0 - left), 1e-9);
        close(l[0], last * (t - slow * (1.0 - left)), 1e-9);
    }
    // A stop, and back again.
    let story = format!(
        "at 0.5ms set m.stop 0.001\nat 1ms set m.torque 0.02{}{}\nat 31ms set m.torque -0.02{}",
        look("6ms"),
        look("30ms"),
        look("36ms")
    );
    let l = looks("", "", &story);
    close(l[0][0], 20.0 * 0.005 * 0.005 / 2.0, 1e-9);
    assert_eq!((l[1][0], l[1][1]), (0.001, 0.0));
    close(l[2][0], 0.001 - 20.0 * 0.005 * 0.005 / 2.0, 1e-9);
}

/// The highest speed of a run, also where nobody looks: 20 rad/s2 from stop to stop, 2 mrad, make sqrt(2 a s).
#[test]
fn the_fastest_a_shaft_has_been() {
    let story = "at 0.5ms set m.stop 0.001\nat 1ms set m.torque 0.02\nat 31ms set m.torque -0.02";
    let (d, image) = build("", "m: Motor\nm.GND -- GND\nm.SHAFT -- AXLE\nnet AXLE\n", story);
    let fastest = |s: &mut Session| {
        let nets = &s.report().unwrap()[0].nets;
        let turning: Vec<f64> = nets.iter().map(|n| n.fastest).filter(|w| *w != 0.0).collect();
        assert!(turning.len() < 2, "{turning:?}");
        turning.first().copied().unwrap_or(0.0)
    };
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    s.begin(&d, &d.scenarios[0], &RunOptions::default()).unwrap();
    s.run_until(6e-3).unwrap();
    close(fastest(&mut s), 0.1, 1e-9);
    s.run_until(30e-3).unwrap();
    close(fastest(&mut s), (2.0 * 20.0 * 0.001_f64).sqrt(), 1e-9);
    s.run_until(60e-3).unwrap();
    close(fastest(&mut s), (2.0 * 20.0 * 0.002_f64).sqrt(), 1e-9);
    // It stands, and what was before no longer counts.
    s.reset_stats().unwrap();
    s.run_until(70e-3).unwrap();
    assert_eq!(fastest(&mut s), 0.0);
}

/// Two motors on one shaft are one with the sum of both.
#[test]
fn a_shaft_adds_up_what_hangs_on_it() {
    let harness = "m: Motor\nm.GND -- GND\nn: Motor(inertia: 0.003)\nn.GND -- GND\nm.SHAFT -- n.SHAFT\n";
    let story = "at 1ms set m.torque 0.03\nat 1ms set n.torque 0.05\nat 11ms set m.look 1\nat 11ms set n.look 1";
    let heard = play("", harness, story);
    let speed = |n: &str| heard[n][0].split(' ').nth(3).unwrap().parse::<f64>().unwrap();
    close(speed("m"), 0.08 / 0.004 * 0.01, 1e-9);
    close(speed("n"), 0.08 / 0.004 * 0.01, 1e-9);
    // Each can ask what the other does.
    assert!(heard["m"][0].contains("others 0.05 0.003"), "{heard:?}");
    assert!(heard["n"][0].contains("others 0.03 0.001"), "{heard:?}");
}

/// 5 V through 100 ohm into 10 ohm, a coil of 1 H with 100 ohm and a diode, all side by side.
#[test]
fn a_part_knows_the_current_through_its_elements() {
    let l = looks("", "VDD -- r: Res(100ohm) -- m.P\nm.N -- GND", "at 1us set m.look 1\nat 400ms set m.look 2");
    // Through a coil u t / L flow at first and u / R in the end.
    for (l, siemens) in l.iter().zip([1e-6 / 1.0, 1.0 / 100.0]) {
        let (r, coil, diode) = (l[2], l[3], l[4]);
        let volts = r * 10.0;
        // The diode at 25 °C; the circuit rounds kT/q to 25.69 mV, which is 0.2 % here. All three
        // come through the 100 ohm, behind the 50 mohm of the supply.
        close(diode, 1e-12 * ((volts / 0.0256926).exp() - 1.0), 2.5e-3);
        close(r + coil + diode, (5.0 - volts) / 100.05, 1e-5);
        close(coil, volts * siemens, 1e-2);
    }
}

/// A part with both ends of its elements on ground, as when a pin touches the one beside it: a source pushes u / R through itself, and nothing
/// goes through the others. The run ended with S021.
#[test]
fn what_flows_with_both_ends_on_ground() {
    let source = |ends: &str| {
        format!(
            "{HEAD}device Shorted {{\n net GND ground\n net N1\n net N2\n N1 -- a: TestPoint\n N2 -- b: TestPoint\n harness {{\n m: Push\n m.GND -- GND\n{ends}\n }}\n}}\n\
             scenario it for 5ms {{ at 4ms set m.look 1 }}\n"
        )
    };
    let amps = |ends: &str| {
        let p = fake::project(&source(ends));
        let d = fake::compile(&p);
        let full = nihilo_native::build(&p, &d).unwrap();
        let small = nihilo_native::small::build(&p, &d, &nihilo_native::build_firmware(&p, &d).unwrap()).unwrap();
        [full, small].map(|image| {
            let notes = notes(&fake::run(&image, &d, "it"));
            notes["m"][0].split(' ').filter_map(|w| w.parse().ok()).collect::<Vec<f64>>()
        })
    };
    for shorted in amps("m.P -- GND\nm.N -- GND") {
        assert_eq!(shorted[..3], [-2.0 / 4.0, 0.0, 0.0]);
        assert!(shorted[3].abs() < 1e-20, "{shorted:?}");
    }
    // One end is as good as the other, and loose ends have a voltage.
    for loose in amps("m.P -- N1\nm.N -- GND") {
        assert!(loose[1] > 0.0 && (loose.iter().sum::<f64>()).abs() < 1e-3 * loose[1], "{loose:?}");
    }
}

/// Messages on the wire, pulses and shafts lie in the state like everything else: neither pieces nor
/// a snapshot carried on by another process change a byte.
#[test]
fn where_a_run_is_cut_changes_nothing() {
    let mut board = format!("{LINE}ta.H -- r1: Res(100ohm) -- ta.L\ntc.H -- r2: Res(100ohm) -- tc.L\n");
    let mut harness = String::from("h: SpiHost\nh.GND -- GND\nt: SpiPart\nt.GND -- GND\n");
    for (n, id) in [("a", 0x101), ("b", 0x102), ("c", 0x103)] {
        board += &format!("t{n}: CanDriver\nt{n}.VCC -- VDD\nt{n}.GND -- GND\nt{n}.S -- s{n}: Res(1kohm) -- GND\n");
        harness += &format!("{n}: CanNode({id})\n{n}.GND -- GND\n{n}.TX -- t{n}.D\n{n}.RX -- t{n}.R\n",);
    }
    harness += &format!("{FOUR}p: Pulser\np.GND -- GND\nf: Follower\nf.GND -- GND\nw: Watcher\nw.GND -- GND\n");
    harness += "p.OUT -- f.IN -- w.IN\nm: Motor(dry: 0.001, viscous: 0.01)\nm.GND -- GND\n";
    let story = "at 1ms send a \"xyz\"\nat 1.05ms send c \"abc\"\nat 1ms send h \"hello there\"
        at 0.9ms set p.duty 0.25\nat 1.21ms set p.duty 0.5\nat 0.8ms set m.torque 0.02\nat 1.3ms set m.look 1";
    harness += "x: Terminal\nx.GND -- GND\ns: Serial(own: 115200baud)\ns.GND -- GND\ns.TX -- x.RX\nx.TX -- s.RX\n";
    let story = format!("{story}\nat 1ms send x \"a\"\nat 1.01ms send s \"b\"");
    let (d, image) = build(&board, &harness, &story);
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        cut(&d, &image, fidelity);
    }
}

fn cut(d: &Design, image: &Image, fidelity: Fidelity) {
    let (sc, end) = (&d.scenarios[0], 0.0015);
    let outcome = |s: &mut Session| (s.report().unwrap(), s.snapshot().unwrap().bytes().unwrap().to_vec());
    let begun = || {
        let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        s.begin(d, sc, &RunOptions::default()).unwrap();
        s
    };
    let mut whole = begun();
    whole.run_until(end).unwrap();
    let whole = outcome(&mut whole);
    let mut pieces = begun();
    for i in 1..=375 {
        // Every 4 us, but never on a whole bit.
        pieces.run_until((i as f64 * 4e-6 - 1.37e-7).min(end)).unwrap();
        if i % 9 == 0 {
            let kept = pieces.snapshot().unwrap();
            pieces = begun();
            pieces.restore(&kept).unwrap();
        }
    }
    pieces.run_until(end).unwrap();
    let pieces = outcome(&mut pieces);
    assert!(whole.0 == pieces.0, "the reports differ");
    let differs = whole.1.iter().zip(&pieces.1).position(|(x, y)| x != y);
    assert_eq!((differs, whole.1.len()), (None, pieces.1.len()));
    let said = whole.0[0].log.iter().filter(|l| l.text.starts_with("heard") || l.text.starts_with("word")).count();
    assert!(said > 12 + 11, "only {said} messages have come");
}

/// What terminal `x` shows, and the notes of the others.
fn with_terminal(board: &str, harness: &str, story: &str) -> (String, BTreeMap<String, Vec<String>>) {
    let (d, image) = build(board, harness, story);
    let r = fake::run(&image, &d, "it");
    (r.nodes[0].consoles["x"].clone(), notes(&r))
}

/// `BitTerminal` reads and makes every bit. It understands parts that send whole characters, and
/// they understand it.
#[test]
fn edges_and_messages_understand_each_other() {
    let wires = "x: BitTerminal(1000000baud)\nx.GND -- GND\na: Serial(1000000baud, own: 1000000baud)\na.GND -- GND\n\
                 a.TX -- x.RX\nx.TX -- a.RX\nb: Serial(1000000baud)\nb.GND -- GND\nb.RX -- a.TX";
    let story = "at 1ms send a \"Hello\"\nat 1.02ms send x \"?U\"";
    let (shown, heard) = with_terminal("", wires, story);
    assert_eq!(shown, "Hello");
    assert_eq!(of(&heard, "a"), ["heard 3f", "heard 55"]);
    // In the middle of the stop bit.
    assert!((time(&heard["a"][0]) - 1020.0 - 9.5).abs() < 0.05, "{heard:?}");
    // Who takes messages beside it hears each once, at the usual time.
    assert_eq!(of(&heard, "b"), ["heard 48", "heard 65", "heard 6c", "heard 6c", "heard 6f"]);
    assert!((time(&heard["b"][4]) - 1050.0).abs() < 0.002, "{heard:?}");

    // Another rate at either side is nonsense at the other.
    let (shown, heard) = with_terminal("", &wires.replace("Terminal(1000000baud)", "Terminal(500000baud)"), story);
    assert_ne!(shown, "Hello");
    assert_ne!(of(&heard, "a"), ["heard 3f", "heard 55"]);
    assert!(!of(&heard, "a").is_empty());
    // Nobody has said at which rate to read edges.
    let (_, heard) = with_terminal("", &wires.replace(", own: 1000000baud", ""), story);
    assert!(heard["a"][0].starts_with("FAULT a character comes bit by bit"), "{heard:?}");
}

/// Characters at another rate are nonsense, and the terminal says which rate it was.
#[test]
fn a_terminal_names_the_speed_of_the_device() {
    let sent = |baud: f64| {
        let harness = format!("x: Terminal\nx.GND -- GND\nb: BitTerminal({baud}baud)\nb.GND -- GND\nb.TX -- x.RX\n");
        let (_, heard) = with_terminal("", &harness, &format!("at 1ms send b \"{}\"", "Hello, world. ".repeat(20)));
        let note = heard["x"].iter().find(|n| n.contains("the device sends")).unwrap_or_else(|| panic!("{baud}: {heard:?}")).clone();
        assert!(note.ends_with(", this terminal listens at 115200"), "{note}");
        let rate = note.split("the device sends ").nth(1).unwrap().split(' ').next().unwrap().parse::<f64>().unwrap();
        (rate, note.contains("which is no usual rate"))
    };
    assert_eq!([9600.0, 19776.0, 921600.0].map(sent), [(9600.0, false), (19200.0, false), (921600.0, false)]);
    let (rate, odd) = sent(74880.0);
    assert!((rate / 74880.0 - 1.0).abs() < 1e-4 && odd, "{rate}");
}

/// The stop bit is looked at 9.5 bit times after the start. A sender that is slower than 9.5/9 has not
/// begun it by then, one faster than 9.5/10 is through with it. 0x35 begins and ends with a low bit.
#[test]
fn a_clock_may_be_wrong_by_5_percent() {
    for (slow, good) in [(1.050, true), (1.060, false), (0.955, true), (0.945, false)] {
        let harness = format!("x: Terminal\nx.GND -- GND\nb: BitTerminal({}baud)\nb.GND -- GND\nb.TX -- x.RX\n", (115200.0 / slow) as u32);
        let (shown, heard) = with_terminal("", &harness, "at 1ms send b \"55\"");
        assert_eq!(shown == "55", good, "{slow}: {shown:?}");
        assert_eq!(!heard.contains_key("x"), good, "{slow}: {heard:?}");
        assert!(good || heard["x"][0].starts_with("framing error 1: the device sends 1"), "{heard:?}");
    }
    // A device without power holds the line low for long.
    let board = "net LINE\nVDD -- up: Res(10k) -- LINE\nLINE -- s: Button -- GND\n";
    let (shown, heard) = with_terminal(board, "x: Terminal\nx.GND -- GND\nx.RX -- LINE\n", "at 1ms press s for 100ms");
    assert_eq!(shown, "");
    assert!(heard["x"][0].contains("the line stays low"), "{heard:?}");
}

/// Behind transceivers the last of them makes the edges.
#[test]
fn a_terminal_hears_through_transceivers() {
    let line = "ta.A -- tb.A\nta.B -- tb.B\nta.A -- r1: Res(100ohm) -- ta.B\ntb.A -- r2: Res(100ohm) -- tb.B\n";
    let mut board = String::from(line);
    for (n, level) in [("a", "VDD"), ("b", "GND")] {
        board += &format!("t{n}: PairDriver\nt{n}.VCC -- VDD\nt{n}.GND -- GND\nt{n}.NRE -- GND\nt{n}.DE -- {level}\n");
    }
    let harness = "a: Serial(1000000baud)\na.GND -- GND\na.TX -- ta.D\nx: BitTerminal(1000000baud)\nx.GND -- GND\nx.RX -- tb.R\n";
    let (shown, _) = with_terminal(&board, harness, "at 1ms send a \"over the pair\"");
    assert_eq!(shown, "over the pair");
    // Edges do not go through, and that is said.
    let turned = harness.replace("a.TX -- ta.D", "x.TX -- ta.D");
    let (_, heard) = with_terminal(&board, &turned, "at 1ms send x \"U\"");
    assert!(heard["ta"][0].starts_with("FAULT edges come here"), "{heard:?}");
    // `world/terminal` says whole characters to whom they reach.
    let end = "b: Serial(1000000baud)\nb.GND -- GND\nb.RX -- tb.R\n";
    let whole = turned.replace("BitTerminal", "Terminal").replace("x.RX -- tb.R\n", "") + end;
    let (_, heard) = with_terminal(&board, &whole, "at 1ms send x \"U\"");
    assert_eq!(of(&heard, "b"), ["heard 55"]);
    assert!(!heard.contains_key("ta"), "{heard:?}");
    // Turned over.
    let swapped = board.replace("ta.A -- tb.A", "ta.A -- tb.B").replace("ta.B -- tb.B", "ta.B -- tb.A");
    let (shown, _) = with_terminal(&swapped, harness, "at 1ms send a \"over the pair\"");
    assert_ne!(shown, "over the pair");
}

/// A transceiver whose model drives its output in the middle of a character that shows there: the character stays whole, and
/// after it the output is where the model wants it. One that lets go does so at once, for its receiver is off.
#[test]
fn an_output_goes_where_its_model_says_after_a_character() {
    let mut board =
        String::from("net HEARD\nta.A -- tb.A\nta.B -- tb.B\nta.A -- r1: Res(100ohm) -- ta.B\nHEARD -- down: Res(10k) -- GND\n");
    for (n, part, level) in [("a", "PairDriver", "VDD"), ("b", "PairMinded", "GND")] {
        board += &format!("t{n}: {part}\nt{n}.VCC -- VDD\nt{n}.GND -- GND\nt{n}.NRE -- GND\nt{n}.DE -- {level}\n");
    }
    let harness =
        "tb.R -- HEARD\na: Serial(1000000baud)\na.GND -- GND\na.TX -- ta.D\nx: BitTerminal(1000000baud)\nx.GND -- GND\nx.RX -- HEARD\n";
    let volts = |before: u32, after: u32| {
        let story = format!("at 0ms set tb.rest {before}\nat 1ms send a \"U\"\nat 1.0042ms set tb.rest {after}");
        let (d, image) = build(&board, harness, &story);
        let sc = Scenario { duration: 1.1e-3, ..d.scenarios[0].clone() };
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        s.run_until(1.05e-3).unwrap();
        let rests = s.volts(0, d.nets.iter().position(|n| n.name == "HEARD").unwrap()).unwrap();
        s.run_until(sc.duration).unwrap();
        (rests, s.finish().unwrap().nodes[0].consoles["x"].clone())
    };
    let (high, text) = volts(0, 1);
    assert!(high > 4.0 && text.contains('U'), "{high} {text:?}");
    let (low, text) = volts(1, 0);
    assert!(low < 0.1 && text.contains('U'), "{low} {text:?}");
    let (free, text) = volts(1, 2);
    assert!(free < 0.1 && !text.contains('U'), "{free} {text:?}");
}

/// In `exact` the pair and the pins of its transceivers have the bits too, and nobody takes them for edges of others.
#[test]
fn the_bits_of_a_pair() {
    let mut board = String::from("ta.A -- tb.A\nta.B -- tb.B\nta.A -- r1: Res(100ohm) -- ta.B\ntb.A -- r2: Res(100ohm) -- tb.B\n");
    let mut harness = String::new();
    for (n, level) in [("a", "VDD"), ("b", "GND")] {
        board += &format!("net TO{n}\nnet FROM{n}\nt{n}: PairDriver\nt{n}.VCC -- VDD\nt{n}.GND -- GND\nt{n}.NRE -- GND\n");
        board += &format!("t{n}.DE -- {level}\nt{n}.D -- TO{n}\nt{n}.R -- FROM{n}\n");
        harness += &format!("{n}: Serial(1000000baud)\n{n}.GND -- GND\n{n}.TX -- TO{n}\n{n}.RX -- FROM{n}\n");
    }
    let (d, image) = build(&board, &harness, "at 1ms send a \"over\"");
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let options = SessionOptions { fidelity, nodes: 1, chain: None };
        let mut s = Session::start(&image, &d, &options).unwrap();
        let heard = notes(&run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap());
        assert_eq!(of(&heard, "b"), ["heard 6f", "heard 76", "heard 65", "heard 72"], "{fidelity:?} {heard:?}");
        assert!(!heard.values().flatten().any(|l| l.starts_with("FAULT")), "{fidelity:?} {heard:?}");
    }
}

/// In `exact` the bits are on the wire: who listens notices nothing, and an oscilloscope sees them.
#[test]
fn exact_puts_the_bits_on_the_wire() {
    let harness = PAIR.replace("@A", "115200baud").replace("@B", "115200baud") + "\n" + CROSSED;
    let (d, image) = build("", &harness, "at 1ms send a \"Uz\"\nat 1ms send b \"!\"");
    let sc = &d.scenarios[0];
    let edges_of = |fidelity| {
        let options = SessionOptions { fidelity, nodes: 1, chain: None };
        let mut s = Session::start(&image, &d, &options).unwrap();
        let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
        let net = d.parts[d.part_by_path("a").unwrap()].pins[0].unwrap();
        (notes(&r), r.nodes[0].nets[net].edges)
    };
    let ((fast, quiet), (exact, loud)) = (edges_of(Fidelity::Fast), edges_of(Fidelity::Exact));
    assert_eq!(fast, exact);
    // 0x55 has ten edges with start and stop; 0x7a = 0111 1010 from the end 0 01011110 1 six.
    assert_eq!((quiet, loud), (1, 1 + 10 + 6));
}

/// The checksum of a token or of data as polynomials divide it, USB 2.0, 8.3.5.
fn checksum(token: bool, body: &[bool]) -> Vec<bool> {
    let (width, poly) = if token { (5, 0b00101u32) } else { (16, 0b1000_0000_0000_0101) };
    let top = 1 << (width - 1);
    let mut rest = (1u32 << width) - 1;
    for &bit in body {
        let out = rest & top != 0;
        rest = (rest << 1) & ((1 << width) - 1);
        rest ^= if out != bit { poly } else { 0 };
    }
    (0..width).rev().map(|i| rest >> i & 1 == 0).collect()
}

/// Bits on the wire of a packet of USB, written after USB 2.0, chapters 7 and 8: SYNC, the identifier,
/// what follows with its checksum, a zero after six ones, and the end.
fn packet_bits(pid: u8, body: &[bool]) -> usize {
    let check = checksum(pid & 3 == 1, body);
    let mut all = vec![false, false, false, false, false, false, false, true];
    all.extend((0..8).map(|i| pid >> i & 1 == 1));
    if pid & 3 != 2 {
        all.extend(body);
        all.extend(check);
    }
    let (mut ones, mut stuffed) = (0, 0);
    for bit in &all {
        ones = if *bit { ones + 1 } else { 0 };
        if ones == 6 {
            (ones, stuffed) = (0, stuffed + 1);
        }
    }
    all.len() + stuffed + 3
}

fn low_first(value: u32, bits: usize) -> Vec<bool> {
    (0..bits).map(|i| value >> i & 1 == 1).collect()
}

fn usb(settings: &str, wires: &str, story: &str) -> BTreeMap<String, Vec<String>> {
    let harness = format!("a: UsbEnd({settings})\nb: UsbEnd\na.GND -- GND\nb.GND -- GND\n{wires}");
    play("", &harness, story)
}

const USB: &str = "a.DP -- b.DP\na.DM -- b.DM";

#[test]
fn a_packet_takes_its_bits() {
    // The examples in "Cyclic Redundancy Checks in USB" of the USB Implementers Forum.
    let shown = |c: Vec<bool>| c.iter().map(|b| if *b { '1' } else { '0' }).collect::<String>();
    let bytes = |all: &[u32]| all.iter().flat_map(|b| low_first(*b, 8)).collect::<Vec<_>>();
    assert_eq!(shown(checksum(true, &[low_first(0x15, 7), low_first(0xe, 4)].concat())), "10111");
    assert_eq!(shown(checksum(true, &[low_first(0x3a, 7), low_first(0xa, 4)].concat())), "11100");
    assert_eq!(shown(checksum(false, &bytes(&[0, 1, 2, 3]))), "1111011101011110");
    assert_eq!(shown(checksum(false, &bytes(&[0x23, 0x45, 0x67, 0x89]))), "0111000000111000");
    let bytes = |byte: u8, n: usize| low_first(byte as u32, 8).repeat(n);
    for (settings, byte, pid, body) in [
        ("pid: 0xc3, length: 1", 'x', 0xc3, bytes(b'x', 1)),
        ("pid: 0x4b, length: 64", '~', 0x4b, bytes(b'~', 64)),
        ("pid: 0x4b, length: 0", 'x', 0x4b, vec![]),
        ("pid: 0xd2, length: 0", 'x', 0xd2, vec![]),
        ("pid: 0x2d, length: 0, token: 0x715", 'x', 0x2d, low_first(0x715, 11)),
        ("pid: 0xa5, length: 0, token: 0x7f", 'x', 0xa5, low_first(0x7f, 11)),
    ] {
        let heard = usb(settings, USB, &format!("at 1ms send a \"{byte}\""));
        assert_eq!(heard["b"].len(), 1, "{settings}: {heard:?}");
        assert!(!heard["b"][0].contains("bad") && !heard.contains_key("a"), "{settings}: {heard:?}");
        // Three bits of pause come before it.
        let us = (packet_bits(pid, &body) + 3) as f64 * 0.083333;
        assert!((time(&heard["b"][0]) - 1000.0 - us).abs() < 0.0011, "{settings}: {heard:?} instead of {us}");
    }
}

#[test]
fn a_pair_of_usb_with_faults() {
    let say = "at 1ms send a \"x\"";
    let fine = "heard 000c3 and 1 times 78";
    let wires = "a.DP -- r1: Res(22ohm) -- b.DP\na.DM -- r2: Res(22ohm) -- b.DM";
    assert_eq!(of(&usb("", wires, say), "b"), [fine]);
    let swapped = usb("", "a.DP -- b.DM\na.DM -- b.DP", say);
    assert_eq!(of(&swapped, "b"), [format!("{fine} bad")]);
    // One wire alone.
    assert!(of(&usb("", "a.DP -- b.DP", say), "b").is_empty());
    let both = usb("", USB, "at 1ms send a \"x\"\nat 1.001ms send b \"y\"");
    assert_eq!(of(&both, "b"), [format!("{fine} bad")]);
    assert_eq!(of(&both, "a"), ["heard 000c3 and 1 times 79 bad"]);
}

/// What a part drives itself at a port stays when it says once more that nothing is passed on to there.
#[test]
fn passing_nothing_on_twice() {
    let board = "t: PairKeeper\nt.VCC -- VDD\nt.GND -- GND\nt.NRE -- VDD\nt.DE -- GND\nnet SAY\nnet OUT\nt.D -- SAY\nt.R -- OUT\nOUT -- up: Res(10k) -- VDD\n";
    let harness = "d: BenchSupply\nd.P -- SAY\nd.N -- GND\n";
    play(
        board,
        harness,
        "at 1ms set d.volts 5V\nexpect volts OUT -0.1V..0.1V from 500us to 900us\nexpect volts OUT -0.1V..0.1V from 1500us",
    );
}
