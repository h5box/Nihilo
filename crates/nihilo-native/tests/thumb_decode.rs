//! The decoder for Thumb against the disassembler of LLVM: every halfword, and long instructions
//! with all combinations of the bits that choose one and everything else at random.

mod cpu;

use cpu::{Random, clang, directory, referee, run};
use nihilo_native::thumb::insn::*;
use nihilo_native::thumb::{Core, decode};

/// Bytes from one instruction to the next: behind each stand NOPs, for a conditional one to end on.
const STRIDE: u32 = 12;

struct Chip {
    core: Core,
    target: &'static str,
    cpu: &'static str,
}
const CHIPS: [Chip; 4] = [
    Chip { core: Core::M4F, target: "thumbv7em-none-eabihf", cpu: "cortex-m4" },
    Chip { core: Core::M0Plus, target: "thumbv6m-none-eabi", cpu: "cortex-m0plus" },
    Chip { core: Core::M33, target: "thumbv8m.main-none-eabihf", cpu: "cortex-m33" },
    Chip { core: Core::M3, target: "thumbv7m-none-eabi", cpu: "cortex-m3" },
];

/// What `llvm-objdump` says of each, and None where it knows no instruction.
fn disassembled(objdump: &str, name: &str, chip: &Chip, code: &[u32], long: bool) -> Vec<Option<String>> {
    let dir = directory(name);
    let (source, object) = (dir.join("code.s"), dir.join("code.o"));
    let nops = "\nnop\nnop\nnop\nnop";
    let line = |c: &u32| if long { format!(".inst.w {c:#x}{nops}\n") } else { format!(".inst.n {c:#x}{nops}\nnop\n") };
    let text = format!(".syntax unified\n.thumb\n{}", code.iter().map(line).collect::<String>());
    std::fs::write(&source, text).unwrap();
    let (source, object) = (source.to_str().unwrap(), object.to_str().unwrap());
    run(&clang(), &[&format!("--target={}", chip.target), "-c", source, "-o", object]);
    let marks = run(objdump, &["-d", "--no-show-raw-insn", &format!("--triple={}", chip.target), &format!("--mcpu={}", chip.cpu), object]);
    let text = String::from_utf8(marks.stdout).unwrap();
    let mut said = vec![None; code.len()];
    for line in text.lines() {
        let Some((at, words)) = line.trim().split_once(':') else { continue };
        let Ok(at) = u32::from_str_radix(at, 16) else { continue };
        if at % STRIDE == 0 && (at / STRIDE) < code.len() as u32 && !words.contains("<unknown>") {
            said[(at / STRIDE) as usize] = Some(words.trim().to_string());
        }
    }
    said
}

fn reg(r: Reg) -> String {
    match r {
        13 => "sp".into(),
        14 => "lr".into(),
        15 => "pc".into(),
        r => format!("r{r}"),
    }
}

fn list(registers: u16) -> String {
    let names: Vec<String> = (0..16).filter(|r| registers >> r & 1 != 0).map(reg).collect();
    format!("{{{}}}", names.join(", "))
}

fn singles(s: &Singles) -> String {
    let (first, count, letter) = if s.double { (s.first / 2, s.count / 2, 'd') } else { (s.first, s.count, 's') };
    format!("{{{}}}", (first..first + count).map(|r| format!("{letter}{r}")).collect::<Vec<_>>().join(", "))
}

fn half(top: bool) -> &'static str {
    if top { "t" } else { "b" }
}

fn small<T: std::fmt::Debug>(of: &T) -> String {
    format!("{of:?}").to_lowercase()
}

fn at_text(at: &At) -> String {
    let n = reg(at.n);
    match at.offset {
        Offset::Imm(0) if at.before && !at.back => format!("[{n}]"),
        Offset::Imm(by) if at.before => format!("[{n}, #{by}]{}", if at.back { "!" } else { "" }),
        Offset::Imm(by) => format!("[{n}], #{by}"),
        Offset::Reg(m, 0) => format!("[{n}, {}]", reg(m)),
        Offset::Reg(m, by) => format!("[{n}, {}, lsl #{by}]", reg(m)),
    }
}

fn condition(c: u8) -> &'static str {
    ["eq", "ne", "hs", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "", ""][usize::from(c)]
}

fn special(n: u8) -> String {
    let names = [
        (5, "ipsr"),
        (6, "epsr"),
        (7, "iepsr"),
        (8, "msp"),
        (9, "psp"),
        (10, "msplim"),
        (11, "psplim"),
        (16, "primask"),
        (17, "basepri"),
        (18, "basepri_max"),
    ];
    let more = [(19, "faultmask"), (20, "control"), (0, "apsr"), (1, "iapsr"), (2, "eapsr"), (3, "xpsr")];
    names.iter().chain(&more).find(|(number, _)| *number == n).unwrap().1.into()
}

/// The instruction in the words of LLVM, all numbers decimal and without what only tells its length.
fn text(insn: &Insn, at: u32) -> String {
    let pc = at + 4;
    let relative = |to: u32| format!("[pc, #{}]", to.wrapping_sub(pc & !3) as i32);
    let size_of = |size: &Size, signed: bool| {
        let sign = if signed { "s" } else { "" };
        format!("{sign}{}", ["b", "h", ""][*size as usize])
    };
    let mark = |s: bool| if s { "s" } else { "" };
    let sign = |signed: bool, yes: &'static str, no: &'static str| if signed { yes } else { no };
    match insn {
        Insn::Data { op, s, d, n, b } => {
            let mut name = small(op);
            let mut words = vec![];
            let tests = matches!(op, Data::Tst | Data::Teq | Data::Cmn | Data::Cmp);
            if !tests {
                name += mark(*s);
                words.push(reg(*d));
            }
            if !matches!(op, Data::Mov | Data::Mvn) {
                words.push(reg(*n));
            }
            match *b {
                Operand::Imm { value, .. } => words.push(format!("#{value}")),
                Operand::Reg { m, shift: Shift::Lsl, by: 0 } => words.push(reg(m)),
                Operand::Reg { m, shift, by } if *op == Data::Mov => {
                    name = format!("{}{}", small(&shift), mark(*s));
                    words.push(reg(m));
                    if shift != Shift::Rrx {
                        words.push(format!("#{by}"));
                    }
                }
                Operand::Reg { m, shift: Shift::Rrx, .. } => words.extend([reg(m), "rrx".into()]),
                Operand::Reg { m, shift, by } => words.extend([reg(m), format!("{} #{by}", small(&shift))]),
            }
            format!("{name} {}", words.join(", "))
        }
        Insn::Shift { shift, s, d, n, m } => format!("{}{} {}, {}, {}", small(shift), mark(*s), reg(*d), reg(*n), reg(*m)),
        Insn::Mov16 { top, d, imm } => format!("{} {}, #{imm}", if *top { "movt" } else { "mov" }, reg(*d)),
        Insn::Adr { d, to } => format!("adr {}, #{}", reg(*d), to.wrapping_sub(pc & !3) as i32),
        Insn::Mul { s, d, n, m } => format!("mul{} {}, {}, {}", mark(*s), reg(*d), reg(*n), reg(*m)),
        Insn::Mla { d, n, m, a } => format!("mla {}, {}, {}, {}", reg(*d), reg(*n), reg(*m), reg(*a)),
        Insn::Mls { d, n, m, a } => format!("mls {}, {}, {}, {}", reg(*d), reg(*n), reg(*m), reg(*a)),
        Insn::Div { signed, d, n, m } => format!("{}div {}, {}, {}", sign(*signed, "s", "u"), reg(*d), reg(*n), reg(*m)),
        Insn::Product { what, d, n, m, a } => {
            let adds = a.is_some();
            let x = |x: &bool| if *x { "x" } else { "" };
            let r = |r: &bool| if *r { "r" } else { "" };
            let name = match what {
                Product::Halves(n, m) => format!("sm{}{}{}", sign(adds, "la", "ul"), half(*n), half(*m)),
                Product::Wide(m) => format!("sm{}w{}", sign(adds, "la", "ul"), half(*m)),
                Product::Dual(e) => format!("sm{}{}", sign(adds, "lad", "uad"), x(e)),
                Product::DualSub(e) => format!("sm{}{}", sign(adds, "lsd", "usd"), x(e)),
                Product::Top(e) => format!("smm{}{}", sign(adds, "la", "ul"), r(e)),
                Product::TopSub(e) => format!("smmls{}", r(e)),
                Product::Differences => format!("usad{}8", sign(adds, "a", "")),
            };
            let words = [Some(*d), Some(*n), Some(*m), *a];
            format!("{name} {}", words.into_iter().flatten().map(reg).collect::<Vec<_>>().join(", "))
        }
        Insn::Long { what, lo, hi, n, m } => {
            let x = |x: &bool| if *x { "x" } else { "" };
            let name = match what {
                Long::Halves(n, m) => format!("smlal{}{}", half(*n), half(*m)),
                Long::Dual(e) => format!("smlald{}", x(e)),
                Long::DualSub(e) => format!("smlsld{}", x(e)),
                other => small(other),
            };
            format!("{name} {}, {}, {}, {}", reg(*lo), reg(*hi), reg(*n), reg(*m))
        }
        Insn::Extend { signed, what, d, n, m, rotate } => {
            let what = ["b", "h", "b16"][*what as usize];
            let name = format!("{}xt{}{what}", sign(*signed, "s", "u"), if n.is_some() { "a" } else { "" });
            let mut words = vec![reg(*d)];
            words.extend(n.map(reg));
            words.push(reg(*m));
            if *rotate != 0 {
                words.push(format!("ror #{rotate}"));
            }
            format!("{name} {}", words.join(", "))
        }
        Insn::Insert { d, n: Some(n), low, width } => format!("bfi {}, {}, #{low}, #{width}", reg(*d), reg(*n)),
        Insn::Insert { d, n: None, low, width } => format!("bfc {}, #{low}, #{width}", reg(*d)),
        Insn::Extract { signed, d, n, low, width } => {
            format!("{}bfx {}, {}, #{low}, #{width}", sign(*signed, "s", "u"), reg(*d), reg(*n))
        }
        Insn::Saturate { signed, d, bits, n, shift, by } => {
            let shift = if *by == 0 { String::new() } else { format!(", {} #{by}", small(shift)) };
            format!("{}sat {}, #{bits}, {}{shift}", sign(*signed, "s", "u"), reg(*d), reg(*n))
        }
        Insn::Saturate16 { signed, d, bits, n } => format!("{}sat16 {}, #{bits}, {}", sign(*signed, "s", "u"), reg(*d), reg(*n)),
        Insn::Bits { what, d, m } => format!("{} {}, {}", small(what), reg(*d), reg(*m)),
        Insn::Parallel { how, lanes, d, n, m } => format!("{}{} {}, {}, {}", small(how), small(lanes), reg(*d), reg(*n), reg(*m)),
        Insn::Saturating { what, d, m, n } => format!("{} {}, {}, {}", small(what), reg(*d), reg(*m), reg(*n)),
        Insn::Sel { d, n, m } => format!("sel {}, {}, {}", reg(*d), reg(*n), reg(*m)),
        Insn::Pack { top, d, n, m, by } => {
            let shift = if *by == 0 { String::new() } else { format!(", {} #{by}", sign(*top, "asr", "lsl")) };
            format!("pkh{} {}, {}, {}{shift}", sign(*top, "tb", "bt"), reg(*d), reg(*n), reg(*m))
        }
        Insn::Load { size, signed, t, at, user } => {
            format!("ldr{}{} {}, {}", size_of(size, *signed), if *user { "t" } else { "" }, reg(*t), at_text(at))
        }
        Insn::Store { size, t, at, user } => {
            format!("str{}{} {}, {}", size_of(size, false), if *user { "t" } else { "" }, reg(*t), at_text(at))
        }
        Insn::LoadLiteral { size, signed, t, from } => format!("ldr{} {}, {}", size_of(size, *signed), reg(*t), relative(*from)),
        Insn::LoadDual { t, t2, at } => format!("ldrd {}, {}, {}", reg(*t), reg(*t2), at_text(at)),
        Insn::LoadDualLiteral { t, t2, from } => format!("ldrd {}, {}, {}", reg(*t), reg(*t2), relative(*from)),
        Insn::StoreDual { t, t2, at } => format!("strd {}, {}, {}", reg(*t), reg(*t2), at_text(at)),
        Insn::LoadMany { n: 13, registers, down: false, back: true } => format!("pop {}", list(*registers)),
        Insn::StoreMany { n: 13, registers, down: true, back: true } => format!("push {}", list(*registers)),
        Insn::LoadMany { n, registers, down, back } | Insn::StoreMany { n, registers, down, back } => {
            let name = if matches!(insn, Insn::LoadMany { .. }) { "ldm" } else { "stm" };
            format!("{name}{} {}{}, {}", sign(*down, "db", ""), reg(*n), sign(*back, "!", ""), list(*registers))
        }
        Insn::LoadOrdered { size, t, n } => format!("lda{} {}, [{}]", size_of(size, false), reg(*t), reg(*n)),
        Insn::StoreOrdered { size, t, n } => format!("stl{} {}, [{}]", size_of(size, false), reg(*t), reg(*n)),
        Insn::LoadExclusive { size, t, n, plus, ordered } => format!(
            "ld{}ex{} {}, {}",
            sign(*ordered, "a", "r"),
            size_of(size, false),
            reg(*t),
            at_text(&At { n: *n, offset: Offset::Imm(*plus as i32), before: true, back: false })
        ),
        Insn::StoreExclusive { size, d, t, n, plus, ordered } => format!(
            "st{}ex{} {}, {}, {}",
            sign(*ordered, "l", "r"),
            size_of(size, false),
            reg(*d),
            reg(*t),
            at_text(&At { n: *n, offset: Offset::Imm(*plus as i32), before: true, back: false })
        ),
        Insn::ClearExclusive => "clrex".into(),
        Insn::Preload { instructions, at, from } => {
            format!("pl{} {}", sign(*instructions, "i", "d"), at.as_ref().map_or_else(|| relative(*from), at_text))
        }
        Insn::Branch { condition: c, to } => format!("b{} {to}", condition(*c)),
        Insn::Call { to } => format!("bl {to}"),
        Insn::Bx { m } => format!("bx {}", reg(*m)),
        Insn::Blx { m } => format!("blx {}", reg(*m)),
        Insn::Table { half: false, n, m } => format!("tbb [{}, {}]", reg(*n), reg(*m)),
        Insn::Table { half: true, n, m } => format!("tbh [{}, {}, lsl #1]", reg(*n), reg(*m)),
        Insn::Cbz { zero, n, to } => format!("cb{}z {}, {to}", sign(*zero, "", "n"), reg(*n)),
        Insn::It { state } => {
            let (first, mask) = (state >> 4, state & 15);
            let more = 3 - mask.trailing_zeros();
            let then = |i| if (mask >> (3 - i) ^ first) & 1 == 0 { 't' } else { 'e' };
            let name = if first == 14 { "al" } else { condition(first) };
            format!("it{} {name}", (0..more).map(then).collect::<String>())
        }
        Insn::Hint(Hint::Other(n @ 0xf0..)) => format!("dbg #{}", n - 0xf0),
        Insn::Hint(Hint::Other(20)) => "csdb".into(),
        Insn::Hint(Hint::Other(n)) => format!("hint #{n}"),
        Insn::Hint(h) => small(h),
        Insn::Barrier(b, option) => {
            let names = [(15, "sy"), (14, "st"), (11, "ish"), (10, "ishst"), (7, "nsh"), (6, "nshst"), (3, "osh"), (2, "oshst")];
            let name = names.iter().find(|n| n.0 == *option && (*b != Barrier::Isb || n.0 == 15));
            format!("{} {}", small(b), name.map_or_else(|| format!("#{option}"), |n| n.1.into()))
        }
        Insn::Svc(n) => format!("svc #{n}"),
        Insn::Bkpt(n) => format!("bkpt #{n}"),
        Insn::Udf(n) => format!("udf #{n}"),
        Insn::Cps { enable, i, f } => format!("cpsi{} {}{}", sign(*enable, "e", "d"), sign(*i, "i", ""), sign(*f, "f", "")),
        Insn::Mrs { d, from } => format!("mrs {}, {}", reg(*d), special(*from)),
        Insn::TestTarget { d, n, user, other } => format!("tt{}{} {}, {}", sign(*other, "a", ""), sign(*user, "t", ""), reg(*d), reg(*n)),
        Insn::Coprocessor(w) => {
            let field = |by: u32| w >> by & 15;
            let (two, p, m) = (sign(w >> 28 & 1 != 0, "2", ""), field(8), field(0));
            let t = if field(12) == 15 { "apsr_nzcv".into() } else { reg(field(12) as Reg) };
            let to = w >> 20 & 1 == 0;
            if w >> 25 & 1 == 0 {
                let name = sign(to, "mcrr", "mrrc");
                format!("{name}{two} p{p}, #{}, {t}, {}, c{m}", field(4), reg(field(16) as Reg))
            } else if w >> 4 & 1 != 0 {
                format!("{}{two} p{p}, #{}, {t}, c{}, c{m}, #{}", sign(to, "mcr", "mrc"), w >> 21 & 7, field(16), w >> 5 & 7)
            } else {
                format!("cdp{two} p{p}, #{}, c{}, c{}, c{m}, #{}", field(20), field(12), field(16), w >> 5 & 7)
            }
        }
        Insn::Msr { to, mask, n } => {
            let part = if *to < 4 { ["", "_g", "_nzcvq", "_nzcvqg"][usize::from(*mask)] } else { "" };
            format!("msr {}{part}, {}", special(*to), reg(*n))
        }
        Insn::Float3 { op, d, n, m } => {
            let name = small(op);
            let name = match name.strip_prefix('f') {
                Some(_) => format!("v{name}"),
                None => format!("v{name}"),
            };
            format!("{name}.f32 s{d}, s{n}, s{m}")
        }
        Insn::Float2 { op: Float2::Round(round), d, m } => format!("vrint{}.f32 s{d}, s{m}", small(round)),
        Insn::FloatChoose { condition: c, d, n, m } => format!("vsel{}.f32 s{d}, s{n}, s{m}", condition(*c)),
        Insn::Float2 { op, d, m } => format!("v{}.f32 s{d}, s{m}", small(op)),
        Insn::FloatImm { d, bits } => format!("vmov.f32 s{d}, #{}", f32::from_bits(*bits)),
        Insn::FloatCompare { d, m, signals } => {
            format!("vcmp{}.f32 s{d}, {}", sign(*signals, "e", ""), m.map_or("#0".into(), |m| format!("s{m}")))
        }
        Insn::Convert { what, d, m } => {
            let int = |signed: &bool| sign(*signed, "s", "u");
            match what {
                Convert::FromInt { signed } => format!("vcvt.f32.{}32 s{d}, s{m}", int(signed)),
                Convert::ToInt { signed, zero } => format!("vcvt{}.{}32.f32 s{d}, s{m}", sign(*zero, "", "r"), int(signed)),
                Convert::Rounded { signed, round } => format!("vcvt{}.{}32.f32 s{d}, s{m}", small(round), int(signed)),
                Convert::FromFixed { signed, bits, fraction } => format!("vcvt.f32.{}{bits} s{d}, s{m}, #{fraction}", int(signed)),
                Convert::ToFixed { signed, bits, fraction } => format!("vcvt.{}{bits}.f32 s{d}, s{m}, #{fraction}", int(signed)),
                Convert::FromHalf { top } => format!("vcvt{}.f32.f16 s{d}, s{m}", half(*top)),
                Convert::ToHalf { top } => format!("vcvt{}.f16.f32 s{d}, s{m}", half(*top)),
            }
        }
        Insn::FloatLoad { what, n, plus } | Insn::FloatStore { what, n, plus } => {
            let name = if matches!(insn, Insn::FloatLoad { .. }) { "vldr" } else { "vstr" };
            let at = At { n: *n, offset: Offset::Imm(*plus), before: true, back: false };
            format!("{name} {}, {}", singles(what).trim_matches(['{', '}']), at_text(&at))
        }
        Insn::FloatLoadLiteral { what, from } => {
            format!("vldr {}, {}", singles(what).trim_matches(['{', '}']), relative(*from))
        }
        Insn::FloatLoadMany { what, n: 13, down: false, back: true } => format!("vpop {}", singles(what)),
        Insn::FloatStoreMany { what, n: 13, down: true, back: true } => format!("vpush {}", singles(what)),
        Insn::FloatLoadMany { what, n, down, back } | Insn::FloatStoreMany { what, n, down, back } => {
            let name = if matches!(insn, Insn::FloatLoadMany { .. }) { "vldm" } else { "vstm" };
            format!("{name}{} {}{}, {}", sign(*down, "db", "ia"), reg(*n), sign(*back, "!", ""), singles(what))
        }
        Insn::FloatToCore { t, n, lane: false } => format!("vmov {}, s{n}", reg(*t)),
        Insn::FloatToCore { t, n, lane: true } => format!("vmov.32 {}, d{}[{}]", reg(*t), n / 2, n % 2),
        Insn::CoreToFloat { t, n, lane: false } => format!("vmov s{n}, {}", reg(*t)),
        Insn::CoreToFloat { t, n, lane: true } => format!("vmov.32 d{}[{}], {}", n / 2, n % 2, reg(*t)),
        Insn::FloatsToCore { t, t2, m, double: true } => format!("vmov {}, {}, d{}", reg(*t), reg(*t2), m / 2),
        Insn::FloatsToCore { t, t2, m, double: false } => format!("vmov {}, {}, s{m}, s{}", reg(*t), reg(*t2), m + 1),
        Insn::CoreToFloats { t, t2, m, double: true } => format!("vmov d{}, {}, {}", m / 2, reg(*t), reg(*t2)),
        Insn::CoreToFloats { t, t2, m, double: false } => format!("vmov s{m}, s{}, {}, {}", m + 1, reg(*t), reg(*t2)),
        Insn::Vmrs { t: 15 } => "vmrs apsr_nzcv, fpscr".into(),
        Insn::Vmrs { t } => format!("vmrs {}, fpscr", reg(*t)),
        Insn::Vmsr { t } => format!("vmsr fpscr, {}", reg(*t)),
    }
}

/// What LLVM said with all numbers decimal, without what only tells the length, and with the
/// first operand of `adds r0, #1` written twice.
fn plain(said: &str) -> String {
    let said = said.split('@').next().unwrap().split(" <").next().unwrap().trim().to_lowercase();
    let said = said.replace(", #-0]", if said.ends_with('!') { ", #0]" } else { "]" }).replace("[pc]", "[pc, #0]");
    let (name, rest) = said.split_once(char::is_whitespace).unwrap_or((&said, ""));
    let name = name.trim_end_matches(".w").trim_end_matches(".n");
    let number = |word: &str| {
        let (before, digits) = word.split_at(word.find(|c: char| c.is_ascii_digit()).unwrap_or(word.len()));
        let Some(hex) = digits.strip_prefix("0x") else {
            // Of floating point, `1.000000e+00`
            let value = digits.parse::<f64>().ok().filter(|_| before.starts_with('#'));
            return value.map_or(word.to_string(), |v| format!("{before}{v}"));
        };
        let end = hex.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(hex.len());
        format!("{before}{}{}", u32::from_str_radix(&hex[..end], 16).unwrap(), &hex[end..])
    };
    let mut words: Vec<String> = rest.split(", ").map(|w| w.trim().split(' ').map(number).collect::<Vec<_>>().join(" ")).collect();
    let three = ["add", "sub", "adc", "sbc", "and", "orr", "eor", "bic", "lsl", "lsr", "asr", "ror", "mul", "rsb", "orn"];
    let name = match name {
        "addw" => "add",
        "subw" => "sub",
        "movw" => "mov",
        _ => name,
    };
    // Down by nothing; a sum with the stack pointer.
    words.iter_mut().filter(|w| *w == "#-0").for_each(|w| *w = "#0".into());
    if name == "add" && words.len() == 3 && words[1] == "sp" && words[0] == words[2] {
        words.swap(1, 2);
    }
    if name == "msr" && ["apsr", "iapsr", "eapsr", "xpsr"].contains(&words[0].as_str()) {
        words[0] += "_nzcvq";
    }
    // Names that later cores or compilers gave to hints, barriers and patterns of UDF.
    let renamed = match name {
        "__brkdiv0" => "udf #249",
        "trap" => "udf #254",
        "pacbti" => "hint #13",
        "bti" => "hint #15",
        "pac" => "hint #29",
        "aut" => "hint #45",
        "ssbb" => "dsb #0",
        "pssbb" => "dsb #4",
        _ => "",
    };
    if !renamed.is_empty() {
        return renamed.into();
    }
    if words.len() == 2 && three.contains(&name.trim_end_matches('s')) {
        words.insert(0, words[0].clone());
    }
    format!("{name} {}", words.join(", ")).trim().into()
}

/// Compares, and returns what only LLVM knows, and how many both know.
fn compared(chip: &Chip, code: &[u32], long: bool, said: &[Option<String>]) -> (Vec<(u32, String)>, usize) {
    let (mut theirs, mut known) = (Vec::new(), 0);
    let mut wrong = Vec::new();
    for (i, (word, said)) in code.iter().zip(said).enumerate() {
        let at = i as u32 * STRIDE;
        let bytes = if long { word.rotate_left(16).to_le_bytes().to_vec() } else { (*word as u16).to_le_bytes().to_vec() };
        let ours = decode(chip.core, &bytes, at, 0).map(|(insn, length)| {
            assert_eq!(length as usize, bytes.len());
            text(&insn, at)
        });
        let said = said.as_ref().map(|s| plain(s));
        known += usize::from(ours.is_some());
        match (ours, said) {
            (None, Some(s)) => theirs.push((*word, s)),
            // LLVM keeps this one for larger cores, but A6.7.72 of the Armv6-M manual has it.
            (Some(s), None) if long && s.starts_with("udf") && chip.core == Core::M0Plus => {}
            (ours, said) if ours != said => wrong.push(format!("{word:08x}: ours {ours:?}, LLVM's {said:?}")),
            _ => {}
        }
    }
    let count = wrong.len();
    wrong.truncate(60);
    assert!(wrong.is_empty(), "{count} differ:\n{}", wrong.join("\n"));
    (theirs, known)
}

/// Whether the manual calls this UNPREDICTABLE or the core lacks it, though LLVM prints it.
fn is_undefined(core: Core, word: u32, long: bool, said: &str) -> bool {
    let name = said.split(' ').next().unwrap();
    let words: Vec<&str> = said.split([' ', ',', '[', ']', '{', '}', '!']).skip(1).filter(|w| !w.is_empty()).collect();
    let has = |w: &str| words.contains(&w);
    let is = |names: &[&str]| names.contains(&name);
    if !long {
        return match word >> 8 {
            // pc and pc; two low registers have a shorter form.
            0x44 | 0x45 => has("pc") || word & 0xc0 == 0,
            // The lowest bits of BX are 0.
            0x47 => word & 7 != 0 || has("pc"),
            // CPS for nothing, for asynchronous aborts, and FAULTMASK on the small core.
            0xb6 => word & 3 == 0 || word & 4 != 0 || core == Core::M0Plus && word & 1 != 0,
            // `it al` with an else, and the condition 15.
            0xbf => word >> 5 & 7 == 7 && (word & 0x10 != 0 || word & 7 != 0),
            _ => false,
        };
    }
    let (n, t, d, m) = (word >> 16 & 15, word >> 12 & 15, word >> 8 & 15, word & 15);
    let loads = word >> 20 & 1 != 0;
    let special = has("sp") || has("pc");
    match word >> 25 {
        // Coprocessors that are not for the maker of the chip, and how they would speak to the memory.
        _ if word >> 26 & 3 == 3 && !matches!(d, 10 | 11) => {
            let pair = word >> 21 & 0x7f == 0b1100010;
            core != Core::M33
                || d > 7
                || name.starts_with("ldc")
                || name.starts_with("stc")
                || special
                || pair && loads && n == t
                || pair && (t == 15 || n == 15)
        }
        // Double precision and its upper sixteen registers.
        _ if word >> 28 == 0xf && word >> 26 & 3 == 3 => true,
        0b1110110 | 0b1110111 if !matches!(d, 10 | 11) => true,
        0b1110110 | 0b1110111 => {
            let upper =
                words.iter().filter_map(|w| w.strip_prefix('d')).any(|w| w.trim_end_matches("[0").parse::<u8>().is_ok_and(|n| n > 15));
            let first = if d == 11 { 2 * t } else { 2 * t + (word >> 22 & 1) };
            let many = name.contains("dm") || name.contains("stm") || name.starts_with("vp");
            let system = is(&["vmrs", "vmsr"]) && (n != 1 || word & 0xef != 0);
            let twice = name == "vmov" && word >> 21 == 0x762 && (n == t || word & 0xd0 != 0x10);
            name.contains(".f64")
                || upper
                || special
                || many && (first + (word & 0xff) > 32 || word & 0xff == 0 || name.ends_with('x'))
                || system
                || twice
                || word & 0x60 != 0 && word & 0x10 != 0
        }
        0b1110101 => word >> 15 & 1 != 0 || special,
        // Registers twice or in the list, and lists that are too short.
        0b1110100 if word >> 22 & 1 == 0 => {
            let list = word & 0xffff;
            let inside = word >> 21 & 1 != 0 && list >> n & 1 != 0;
            n == 15 || inside || list.count_ones() < 2 || list >> 13 & 1 != 0 || if loads { list >> 14 == 3 } else { list >> 15 != 0 }
        }
        0b1110100 if is(&["tt", "ttt", "tta", "ttat"]) => special || word & 0x3f != 0,
        0b1110100 => {
            let back = word >> 21 & 1 != 0;
            special
                || back && (n == t || n == d)
                || is(&["ldrd"]) && t == d
                || (name.starts_with("strex") || name.starts_with("stlex")) && [d, m].iter().any(|d| *d == n || *d == t)
        }
        0b1111100 => special || word >> 11 & 1 != 0 && word >> 8 & 1 != 0 && n == t,
        0b1111101 if word >> 24 & 1 == 0 => {
            special
                || t != 15
                || word >> 7 & 1 != 0 && word >> 4 & 0x40 != 0
                || is(&["rbit", "rev", "rev16", "revsh", "clz"]) && n != m
                || name.contains("xt") && word >> 6 & 1 != 0
        }
        0b1111101 => special || name.starts_with("sml") || name.starts_with("um") || name == "smull" && t == d,
        // A constant repeated that is 0.
        0b1111000 | 0b1111010 if word >> 15 & 1 == 0 => special || word & 0xff == 0,
        // Bits that are 0, and fields that end behind the register or before they begin.
        _ if word >> 15 & 1 == 0 => {
            let low = word >> 10 & 28 | word >> 6 & 3;
            let field = if name.starts_with("bf") { word & 31 < low } else { low + (word & 31) > 31 };
            special || word >> 5 & 1 != 0 || word >> 26 & 1 != 0 || name.contains('f') && field
        }
        // Special registers that do not exist, and ones that are missing.
        _ => is(&["mrs", "msr"]) || is(&["hint"]) && n != 15,
    }
}

fn compare(objdump: &str, name: &str, code: &[u32], long: bool, enough: [usize; 4]) {
    std::thread::scope(|s| {
        for (chip, enough) in CHIPS.iter().zip(enough) {
            s.spawn(move || {
                let said = disassembled(objdump, &format!("thumb-{name}-{:?}", chip.core), chip, code, long);
                let (theirs, known) = compared(chip, code, long, &said);
                let missing: Vec<String> =
                    theirs.iter().filter(|(w, s)| !is_undefined(chip.core, *w, long, s)).map(|(w, s)| format!("{w:08x} {s}")).collect();
                assert!(missing.is_empty(), "{:?} lacks {}:\n{:#x?}", chip.core, missing.len(), &missing[..missing.len().min(60)]);
                assert!(known >= enough, "{:?}: {known}", chip.core);
            });
        }
    });
}

#[test]
fn every_halfword() {
    let Some(objdump) = referee(&["llvm-objdump", "llvm-objdump-18"]) else { return };
    compare(&objdump, "short", &(0..0xe800).collect::<Vec<u32>>(), false, [58200, 56900, 58200, 58200]);
}

#[test]
fn long_instructions() {
    let Some(objdump) = referee(&["llvm-objdump", "llvm-objdump-18"]) else { return };
    let mut random = Random(1);
    let mut any = |first: u32| first << 16 | random.next() & 0xffff;
    // The first half chooses most, so each of them comes, with several others behind it.
    let mut code: Vec<u32> = (0xe800..=0xffff).flat_map(|first| [first; 24]).map(&mut any).collect();
    // Those that ask for many bits of the second half as well.
    let picky = [0xf3af, 0xf3bf, 0xf3ef, 0xf380, 0xf385, 0xeef1, 0xeee1, 0xe8d3, 0xe8c5, 0xe853, 0xfab4, 0xfa94, 0xfa1f, 0xf32a, 0xf3a4];
    code.extend(picky.into_iter().flat_map(|first| (0..0x10000).step_by(7).map(move |second| first << 16 | second)));
    code.extend((0..=0xffffu32).step_by(3).map(|second| 0xf3ef_8000 | second & 0xfff));
    code.extend((0..=0xff).flat_map(|n| [0xf3af_8000, 0xf3bf_8f00, 0xf380_8800, 0xf381_8c00, 0xe8d3_f000, 0xeef1_0a00].map(|w| w | n)));
    compare(&objdump, "long", &code, true, [50000, 5000, 50000, 30000]);
}
