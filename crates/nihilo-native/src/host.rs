//! Programs for the computer this runs on: how they are compiled and what they are linked with.
//!
//! On Windows clang comes without a C library, and that of Visual Studio takes gigabytes. The one
//! that belongs to the system, `ucrtbase.dll`, has all that is needed; its declarations are in
//! `rt/windows/`, the names it exports below.

use crate::build::Unit;
use crate::cc::{Built, Cc, HOST_FLAGS, Key};
use nihilo_ir::{Diag, Diags};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What a program is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Linux,
    Mac,
    /// With a processor of the x86-64 family, or one that takes itself for one, as Arm does there.
    Windows,
    /// A web page: a module of WebAssembly that the page runs and asks, see `rt/web`.
    Web,
}

/// Headers of C as the models see them in a page. Those that ask nothing of a system are the ones for Windows.
const WEB: &[(&str, &str)] = &[
    ("assert.h", include_str!("../rt/windows/assert.h")),
    ("math.h", include_str!("../rt/windows/math.h")),
    ("stdlib.h", include_str!("../rt/windows/stdlib.h")),
    ("string.h", include_str!("../rt/windows/string.h")),
    ("stdio.h", include_str!("../rt/web/stdio.h")),
    ("signal.h", include_str!("../rt/windows/signal.h")),
    ("print.h", include_str!("../rt/web/print.h")),
    ("base.c", include_str!("../rt/web/base.c")),
    ("floats.c", include_str!("../rt/web/floats.c")),
];

/// The page has no standard output, no standard input and nothing to begin with but what it asks for.
const WEB_FLAGS: &[&str] =
    &["--target=wasm32-unknown-unknown", "-nostdlibinc", "-DNH_PAGE", "-mbulk-memory", "-msign-ext", "-mnontrapping-fptoint"];

/// Whoever has clang but not what it needs for a page.
pub const NO_WEB: &str = "clang compiles for a page if it knows wasm32 (`clang --print-targets` lists it; that of Apple does not) and finds the \
                      linker wasm-ld, which comes with lld: install both from LLVM, on Debian and Ubuntu `apt install clang lld`; \
                      NIHILO_CLANG names clang if it lies elsewhere";

const WINDOWS: &[(&str, &str)] = &[
    ("assert.h", include_str!("../rt/windows/assert.h")),
    ("math.h", include_str!("../rt/windows/math.h")),
    ("signal.h", include_str!("../rt/windows/signal.h")),
    ("stdio.h", include_str!("../rt/windows/stdio.h")),
    ("stdlib.h", include_str!("../rt/windows/stdlib.h")),
    ("string.h", include_str!("../rt/windows/string.h")),
    ("time.h", include_str!("../rt/windows/time.h")),
    ("base.c", include_str!("../rt/windows/base.c")),
    ("kernel32.def", KERNEL),
    ("ucrtbase.def", LIBRARY),
];

const KERNEL: &str = "LIBRARY kernel32.dll
EXPORTS
ConvertThreadToFiber
CreateFiber
CreateThread
DeleteFiber
ExitProcess
GetCurrentProcess
GetProcessHeap
GetProcessTimes
GetStdHandle
HeapAlloc
HeapFree
ReadFile
SetErrorMode
SetThreadStackGuarantee
SetUnhandledExceptionFilter
Sleep
SwitchToFiber
TerminateProcess
WriteFile
";

const LIBRARY: &str = "LIBRARY ucrtbase.dll
EXPORTS
__acrt_iob_func
__stdio_common_vfprintf
__stdio_common_vsprintf
__stdio_common_vsscanf
_hypot
_hypotf
_setmode
_timespec64_get
abort
abs
acos
acosf
acosh
acoshf
asin
asinf
asinh
asinhf
atan
atan2
atan2f
atanf
atanh
atanhf
atof
atoi
atol
bsearch
cbrt
cbrtf
ceil
ceilf
copysign
copysignf
cos
cosf
cosh
coshf
erf
erfc
erfcf
erff
exit
exp
exp2
exp2f
expf
expm1
expm1f
fdim
fdimf
fflush
floor
floorf
fma
fmaf
fmax
fmaxf
fmin
fminf
fmod
fmodf
fputc
fputs
fread
frexp
fwrite
labs
ldexp
llabs
llrint
llround
log
log10
log10f
log1p
log1pf
log2
log2f
logf
lrint
lrintf
lround
lroundf
memchr
memcmp
memcpy
memmove
memset
modf
nearbyint
nearbyintf
nextafter
nextafterf
pow
powf
qsort
remainder
remainderf
rint
rintf
round
roundf
sin
sinf
sinh
sinhf
sqrt
sqrtf
strcat
strchr
strcmp
strcpy
strcspn
strlen
strncat
strncmp
strncpy
strpbrk
strrchr
strspn
strstr
strtod
strtok
strtol
strtoll
strtoul
strtoull
tan
tanf
tanh
tanhf
trunc
truncf
";

const PRINT: &str = include_str!("../rt/web/print.h");

/// Mathematics and the printing of fractions, out of musl. What nobody asks for the linker leaves out.
const MUSL: &[(&str, &str)] = &[
    ("__cos.c", include_str!("../rt/web/musl/__cos.c")),
    ("__expo2.c", include_str!("../rt/web/musl/__expo2.c")),
    ("__math_divzero.c", include_str!("../rt/web/musl/__math_divzero.c")),
    ("__math_invalid.c", include_str!("../rt/web/musl/__math_invalid.c")),
    ("__math_oflow.c", include_str!("../rt/web/musl/__math_oflow.c")),
    ("__math_uflow.c", include_str!("../rt/web/musl/__math_uflow.c")),
    ("__math_xflow.c", include_str!("../rt/web/musl/__math_xflow.c")),
    ("__rem_pio2.c", include_str!("../rt/web/musl/__rem_pio2.c")),
    ("__rem_pio2_large.c", include_str!("../rt/web/musl/__rem_pio2_large.c")),
    ("__sin.c", include_str!("../rt/web/musl/__sin.c")),
    ("__tan.c", include_str!("../rt/web/musl/__tan.c")),
    ("acos.c", include_str!("../rt/web/musl/acos.c")),
    ("acosh.c", include_str!("../rt/web/musl/acosh.c")),
    ("asin.c", include_str!("../rt/web/musl/asin.c")),
    ("asinh.c", include_str!("../rt/web/musl/asinh.c")),
    ("atan.c", include_str!("../rt/web/musl/atan.c")),
    ("atan2.c", include_str!("../rt/web/musl/atan2.c")),
    ("atanh.c", include_str!("../rt/web/musl/atanh.c")),
    ("atomic.h", include_str!("../rt/web/musl/atomic.h")),
    ("cbrt.c", include_str!("../rt/web/musl/cbrt.c")),
    ("cos.c", include_str!("../rt/web/musl/cos.c")),
    ("cosh.c", include_str!("../rt/web/musl/cosh.c")),
    ("endian.h", include_str!("../rt/web/musl/endian.h")),
    ("erf.c", include_str!("../rt/web/musl/erf.c")),
    ("exp.c", include_str!("../rt/web/musl/exp.c")),
    ("exp2.c", include_str!("../rt/web/musl/exp2.c")),
    ("exp_data.c", include_str!("../rt/web/musl/exp_data.c")),
    ("exp_data.h", include_str!("../rt/web/musl/exp_data.h")),
    ("expm1.c", include_str!("../rt/web/musl/expm1.c")),
    ("fdim.c", include_str!("../rt/web/musl/fdim.c")),
    ("features.h", include_str!("../rt/web/musl/features.h")),
    ("fma.c", include_str!("../rt/web/musl/fma.c")),
    ("fmod.c", include_str!("../rt/web/musl/fmod.c")),
    ("fmt_fp.c", include_str!("../rt/web/musl/fmt_fp.c")),
    ("fp_arch.h", include_str!("../rt/web/musl/fp_arch.h")),
    ("frexp.c", include_str!("../rt/web/musl/frexp.c")),
    ("hypot.c", include_str!("../rt/web/musl/hypot.c")),
    ("ldexp.c", include_str!("../rt/web/musl/ldexp.c")),
    ("libm.h", include_str!("../rt/web/musl/libm.h")),
    ("log.c", include_str!("../rt/web/musl/log.c")),
    ("log10.c", include_str!("../rt/web/musl/log10.c")),
    ("log1p.c", include_str!("../rt/web/musl/log1p.c")),
    ("log2.c", include_str!("../rt/web/musl/log2.c")),
    ("log2_data.c", include_str!("../rt/web/musl/log2_data.c")),
    ("log2_data.h", include_str!("../rt/web/musl/log2_data.h")),
    ("log_data.c", include_str!("../rt/web/musl/log_data.c")),
    ("log_data.h", include_str!("../rt/web/musl/log_data.h")),
    ("modf.c", include_str!("../rt/web/musl/modf.c")),
    ("nextafter.c", include_str!("../rt/web/musl/nextafter.c")),
    ("own.h", include_str!("../rt/web/musl/own.h")),
    ("pow.c", include_str!("../rt/web/musl/pow.c")),
    ("pow_data.c", include_str!("../rt/web/musl/pow_data.c")),
    ("pow_data.h", include_str!("../rt/web/musl/pow_data.h")),
    ("remainder.c", include_str!("../rt/web/musl/remainder.c")),
    ("remquo.c", include_str!("../rt/web/musl/remquo.c")),
    ("round.c", include_str!("../rt/web/musl/round.c")),
    ("scalbn.c", include_str!("../rt/web/musl/scalbn.c")),
    ("sin.c", include_str!("../rt/web/musl/sin.c")),
    ("sinh.c", include_str!("../rt/web/musl/sinh.c")),
    ("tan.c", include_str!("../rt/web/musl/tan.c")),
    ("tanh.c", include_str!("../rt/web/musl/tanh.c")),
];

/// The files of musl with what each of them is compiled with.
fn musl(cc: &Cc, flags: &[String]) -> Result<Vec<Unit>, Diags> {
    let files = MUSL.iter().map(|(name, text)| (format!("musl/{name}"), *text));
    let dir = cc.directory(files.chain([("print.h".into(), PRINT)]))?.join("musl");
    let own = ["-w".into(), format!("-I{}", dir.display()), "-include".into(), dir.join("own.h").display().to_string()];
    let flags = [flags, &own].concat();
    Ok(MUSL.iter().filter(|(name, _)| name.ends_with(".c")).map(|(name, _)| (dir.join(name), flags.clone())).collect())
}

/// So often something is tried that the system refuses for now, and so long later each time: 1.4 s in all.
const TRIES: u32 = 8;
const PAUSE: Duration = Duration::from_millis(50);

/// What a scanner for viruses is looking at, Windows gives to nobody else: access is denied (5), or another
/// process is using the file (32). That is over in a moment.
fn is_taken(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32))
}

/// Why something still did not work, for whoever can do something about it.
pub(crate) fn taken_help(e: &io::Error, at: &Path) -> Option<String> {
    let dir = at.parent().unwrap_or(at).display();
    (cfg!(windows) && is_taken(e)).then(|| {
        format!(
            "a scanner for viruses may hold what was just compiled: exclude {dir}, or let NIHILO_COMPILED name a directory that is excluded"
        )
    })
}

impl Host {
    /// Does it, and on Windows again if somebody has the file for a moment.
    pub fn patiently<T>(self, mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        for i in 1..TRIES {
            match act() {
                Err(e) if self == Host::Windows && is_taken(&e) => std::thread::sleep(PAUSE * i),
                done => return done,
            }
        }
        act()
    }

    pub fn here() -> Host {
        match () {
            () if cfg!(windows) => Host::Windows,
            () if cfg!(target_os = "macos") => Host::Mac,
            () => Host::Linux,
        }
    }

    /// What every C file of a program is compiled with.
    pub fn flags(self, cc: &Cc) -> Result<Vec<String>, Diags> {
        let mut flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
        if self == Host::Windows {
            let own = cc.directory(WINDOWS.iter().copied())?;
            // C as GCC and Linux have it. Microsoft's has constants of `enum` of 32 bits at the most, so that
            // `20 * NH_MS` in one would be another number.
            flags.extend(["--target=x86_64-pc-windows-gnu".into(), "-mno-ms-bitfields".into(), "-nostdlibinc".into()]);
            flags.push(format!("-I{}", own.display()));
        }
        if self == Host::Web {
            let own = cc.directory(WEB.iter().copied())?;
            flags.extend(WEB_FLAGS.iter().map(|f| f.to_string()));
            flags.push(format!("-I{}", own.display()));
        }
        Ok(flags)
    }

    /// The same program with mathematics of our own in place of that of the C library, which each computer and each version of the
    /// library may round in its own way.
    pub fn link_alike(self, cc: &Cc, objects: &[PathBuf]) -> Result<PathBuf, Diags> {
        // Not the headers of the system: it has a `features.h` too.
        let web = cc.directory(WEB.iter().copied())?;
        let mut flags = self.flags(cc)?;
        // Or the libraries of the system would be offered them as well, and their names stood in the program.
        flags.push("-fvisibility=hidden".into());
        if self != Host::Windows {
            flags.extend(["-nostdlibinc".into(), format!("-I{}", web.display())]);
        }
        let mut library = musl(cc, &flags)?;
        // What has one result only is taken from the system as before.
        library.retain(|(path, _)| path.file_name().is_none_or(|name| name != "fmt_fp.c" && name != "round.c"));
        flags.push("-fno-builtin".into());
        library.push((web.join("floats.c"), flags));
        let mut all = objects.to_vec();
        all.extend(cc.objects(&library, Key::Path)?.into_iter().map(|b| b.path));
        match self {
            // Without the names of what lies in it, so that those of what it asks for are left.
            Host::Linux => cc.link(&all, &["-O2", "-fuse-ld=lld", "-lm", "-Wl,--gc-sections,--strip-all"], "exe"),
            _ => self.link(cc, &all),
        }
    }

    /// Links objects to a program.
    pub fn link(self, cc: &Cc, objects: &[PathBuf]) -> Result<PathBuf, Diags> {
        match self {
            Host::Linux => cc.link(objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe"),
            // Its own linker, which is always there.
            Host::Mac => cc.link(objects, &["-O2", "-lm"], "exe"),
            Host::Web => {
                let own = cc.directory(WEB.iter().copied())?;
                let flags = self.flags(cc)?;
                let mut library = musl(cc, &flags)?;
                library.extend(["base.c", "floats.c"].map(|name| (own.join(name), flags.clone())));
                let mut all = objects.to_vec();
                all.extend(cc.objects(&library, Key::Path)?.into_iter().map(|b| b.path));
                let linker = cc.wasm_linker()?.map_err(|what| Diag::error("T010", format!("clang {what}")).help(NO_WEB))?;
                let linker = format!("-fuse-ld={}", linker.display());
                let flags = [
                    "--target=wasm32-unknown-unknown",
                    &linker,
                    "-nostdlib",
                    "-Wl,--no-entry",
                    "-Wl,-z,stack-size=1048576",
                    "-Wl,--stack-first",
                    "-Wl,--gc-sections",
                    "-Wl,--strip-all",
                ];
                cc.link(&all, &flags, "wasm")
            }
            Host::Windows => {
                let own = cc.directory(WINDOWS.iter().copied())?;
                let mut all = objects.to_vec();
                all.push(cc.object(&own.join("base.c"), &self.flags(cc)?, Key::Path)?.path);
                for library in ["kernel32", "ucrtbase"] {
                    let Built { path, .. } = cc.imports(&own.join(format!("{library}.def")))?;
                    all.push(path);
                }
                // Its linker is the one that is always there. /Brepro: no time of day in the file.
                let flags = ["--target=x86_64-pc-windows-msvc", "-fuse-ld=lld", "-nostdlib", "-Wl,/subsystem:console,/Brepro"];
                cc.link(&all, &flags, "exe")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a Mac an object has no second name for a function, among others; clang says so on every system.
    #[test]
    fn a_mac_takes_our_mathematics() {
        let dir = std::env::temp_dir().join(format!("nihilo-for-a-mac-{}", std::process::id()));
        let cc = Cc::new(&dir).unwrap();
        let web = cc.directory(WEB.iter().copied()).unwrap();
        let mut flags = Host::Mac.flags(&cc).unwrap();
        flags.extend(["--target=arm64-apple-macos13".into(), "-nostdlibinc".into(), format!("-I{}", web.display())]);
        let mut library = musl(&cc, &flags).unwrap();
        library.push((web.join("floats.c"), flags));
        cc.objects(&library, Key::Path).map_err(|e| format!("{e:?}")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
