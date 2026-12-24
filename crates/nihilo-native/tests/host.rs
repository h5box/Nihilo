//! Programs for this computer, and what stands in for the C library on Windows.

use nihilo_native::Host;
use nihilo_native::cc::{Cc, Key};
use std::path::PathBuf;
use std::process::Command;

/// Whatever goes wrong is its exit code. The numbers are those of C11, or follow from it.
const PROGRAM: &str = r#"
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* As on Linux: Microsoft's rules would cut the first to 32 bits and give each field a place of its own. */
enum { LONG = 20000000000 };
struct fields {
    uint8_t a : 4;
    uint16_t b : 12;
};
_Static_assert(LONG / 10 == 2000000000 && sizeof(struct fields) == 2, "C as on Linux");

static int larger(const void *a, const void *b) {
    return *(const int *)a - *(const int *)b;
}

/* More than a page of stack, each of it touched. */
static __attribute__((noinline)) int deep(volatile int n) {
    volatile char room[100000];
    for (int i = 0; i < 100000; i += 1000)
        room[i] = (char)(i / 1000 + n);
    return room[99000];
}

int main(int count, char **names) {
    (void)names;
    volatile uint64_t big = 0x123456789abcdefu, small = (uint64_t)(count > 0 ? 1000003 : 0);
    unsigned __int128 wide = (unsigned __int128)big * 0xfedcba987654321u;
    if ((uint64_t)(wide / 0xfedcba987654321u) != big || wide % 0xfedcba987654321u)
        return 1;
    /* Neither half of the divisor is empty. */
    unsigned __int128 divisor = ((unsigned __int128)small << 64) | 5;
    if ((uint64_t)((divisor * 77 + 3) / divisor) != 77 || (uint64_t)((divisor * 77 + 3) % divisor) != 3)
        return 2;
    char text[80];
    if (snprintf(text, 8, "%s", "0123456789") != 10 || strcmp(text, "0123456"))
        return 3;
    snprintf(text, sizeof text, "%.17g %zu %llu %e", 0.1, sizeof text, (unsigned long long)big, 1e-5);
    if (strcmp(text, "0.10000000000000001 80 81985529216486895 1.000000e-05"))
        return 4;
    char *block = aligned_alloc(64, 128);
    if ((uintptr_t)block % 64)
        return 5;
    strcpy(block, "kept");
    block = realloc(block, 100000);
    if (strcmp(block, "kept"))
        return 6;
    free(block);
    int *zeros = calloc(1000, sizeof *zeros);
    for (int i = 0; i < 1000; i++)
        if (zeros[i])
            return 7;
    free(zeros);
    int numbers[] = {3, 1, 2};
    qsort(numbers, 3, sizeof *numbers, larger);
    if (numbers[0] != 1 || numbers[2] != 3)
        return 8;
    if (lrint(2.5) != 2 || lround(2.5) != 3 || hypot(3, 4) != 5 || !isfinite(sqrt(2)) || !isnan(NAN))
        return 9;
    if (deep(1) != 100)
        return 10;
    int year;
    char month[4];
    if (sscanf("in 2026 Dec", "in %d %3s", &year, month) != 2 || year != 2026 || strcmp(month, "Dec"))
        return 11;
    fprintf(stderr, "said\n");
    return 0;
}
"#;

fn built(host: Host) -> Option<PathBuf> {
    let cache = std::env::temp_dir().join(format!("nihilo-host-{host:?}-{}", std::process::id()));
    let cc = Cc::new(&cache).unwrap();
    if host != Host::here() && !Command::new("lld-link").arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("lld-link is not installed, nothing was tested");
        return None;
    }
    let dir = cc.directory([("main.c", PROGRAM)]).unwrap();
    let main = cc.object(&dir.join("main.c"), &host.flags(&cc).unwrap(), Key::Path).unwrap();
    assert!(main.warnings.0.is_empty(), "{:?}", main.warnings);
    Some(host.link(&cc, &[main.path]).unwrap())
}

#[test]
fn a_program_for_this_computer() {
    let exe = built(Host::here()).unwrap();
    let out = Command::new(&exe).output().unwrap();
    assert_eq!((out.status.code(), &*String::from_utf8_lossy(&out.stderr).replace('\r', "")), (Some(0), "said\n"));
    std::fs::remove_dir_all(exe.parent().unwrap()).unwrap();
}

/// Clang and lld are all it takes, on any system.
#[test]
fn a_program_for_windows() {
    let Some(exe) = built(Host::Windows) else { return };
    let bytes = std::fs::read(&exe).unwrap();
    assert_eq!(&bytes[..2], b"MZ");
    let named = |dll: &[u8]| bytes.windows(dll.len()).any(|w| w.eq_ignore_ascii_case(dll));
    assert!(named(b"ucrtbase.dll") && !named(b"vcruntime") && !named(b"msvcrt"));
    std::fs::remove_dir_all(exe.parent().unwrap()).unwrap();
}
