//! Programs for the computer this runs on: how they are compiled and what they are linked with.
//!
//! On Windows clang comes without a C library, and that of Visual Studio takes gigabytes. The one
//! that belongs to the system, `ucrtbase.dll`, has all that is needed; its declarations are in
//! `rt/windows/`, the names it exports below.

use crate::cc::{Built, Cc, HOST_FLAGS, Key};
use nihilo_ir::Diags;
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
}

const WINDOWS: &[(&str, &str)] = &[
    ("assert.h", include_str!("../rt/windows/assert.h")),
    ("math.h", include_str!("../rt/windows/math.h")),
    ("signal.h", include_str!("../rt/windows/signal.h")),
    ("stdio.h", include_str!("../rt/windows/stdio.h")),
    ("stdlib.h", include_str!("../rt/windows/stdlib.h")),
    ("string.h", include_str!("../rt/windows/string.h")),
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
            "a scanner for viruses may hold what was just compiled: exclude {dir}, or let NIHILO_CACHE name a directory that is excluded"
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
        Ok(flags)
    }

    /// Links objects to a program.
    pub fn link(self, cc: &Cc, objects: &[PathBuf]) -> Result<PathBuf, Diags> {
        match self {
            Host::Linux => cc.link(objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe"),
            // Its own linker, which is always there.
            Host::Mac => cc.link(objects, &["-O2", "-lm"], "exe"),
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
