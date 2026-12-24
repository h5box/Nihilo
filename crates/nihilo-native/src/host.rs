//! Programs for the computer this runs on: how they are compiled and what they are linked with.
//!
//! On Windows clang comes without a C library, and that of Visual Studio takes gigabytes. The one
//! that belongs to the system, `ucrtbase.dll`, has all that is needed; its declarations are in
//! `rt/windows/`, the names it exports below.

use crate::cc::{Built, Cc, HOST_FLAGS, Key};
use nihilo_ir::Diags;
use std::path::PathBuf;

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
CreateThread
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

impl Host {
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
