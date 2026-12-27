/* flash.c - erasing and programming: chapter 5 of the reference manual, table 18 of the datasheet. */
#include "rig.h"

enum { FPRGM = 1, SECERS = 2, BANKERS = 4, ERSTR = 0x40, OPLK = 0x80 };
enum { OBF = 1, PRGMERR = 4, ODF = 0x20 };
#define PLACE 0x0801fc00u /* the last sector */

static void unlocks(void) {
    set(FLASH_UNLOCK, 0x45670123);
    set(FLASH_UNLOCK, 0xcdef89ab);
    CHECK(!(get(FLASH_CTRL) & OPLK));
}

static nh_time takes(void) {
    CHECK(get(FLASH_STS) & OBF);
    nh_time from = bench_now(b);
    CHECK(wait_bits(FLASH_STS, OBF, 0, NH_S));
    return bench_now(b) - from;
}

TEST(keys) {
    rig_start();
    set(FLASH_CTRL, FPRGM);
    expect_fault("while it is locked");
    unlocks();
    set(FLASH_CTRL, OPLK);
    CHECK(get(FLASH_CTRL) == OPLK);
    unlocks();
    no_fault();
}

TEST(erases_and_programs) {
    rig_start();
    unlocks();
    set(FLASH_ADDR, PLACE + 0x123);
    set(FLASH_CTRL, SECERS);
    set(FLASH_CTRL, SECERS | ERSTR);
    CHECK_NEAR(takes(), 6600 * NH_US, 20 * NH_US);
    CHECK(get(FLASH_STS) == ODF && !(get(FLASH_CTRL) & ERSTR));
    set(FLASH_STS, ODF);
    CHECK(get(FLASH_STS) == 0);
    CHECK(get(PLACE) == ~0u && get(PLACE + 0x3fc) == ~0u);
    set(FLASH_CTRL, FPRGM);
    set(PLACE, 0x12345678);
    CHECK_NEAR(takes(), 60 * NH_US, 2 * NH_US);
    CHECK(get(PLACE) == 0x12345678);
    /* 5.2.3: what is not erased takes nothing but zeros. */
    set(FLASH_STS, ODF);
    set(PLACE, 0x12345670);
    CHECK(get(FLASH_STS) == PRGMERR && get(PLACE) == 0x12345678);
    set(FLASH_STS, PRGMERR);
    set(PLACE, 0);
    takes();
    CHECK(get(PLACE) == 0 && get(FLASH_STS) == ODF);
    no_fault();
}

TEST(mistakes) {
    rig_start();
    unlocks();
    set(PLACE, 1);
    expect_fault("without FPRGM");
    set(FLASH_ADDR, 0x08020000);
    set(FLASH_CTRL, SECERS | ERSTR);
    expect_fault("no sector of the flash at 0x08020000");
    set(FLASH_CTRL, ERSTR);
    expect_fault("one of SECERS and BANKERS");
}

int main(void) {
    RUN(keys);
    RUN(erases_and_programs);
    RUN(mistakes);
    return verdict();
}
