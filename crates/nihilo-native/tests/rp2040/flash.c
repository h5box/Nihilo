/* flash.c - what programs do with the flash through the ROM, DS 2.8.3.1.3, as the SDK does it: connect, leave XIP,
 * erase or program, empty the cache, read again. */
#include "rig.h"
#include <string.h>

enum { CODE = 0x20001000, RAM = 0x20000000, DATA = 0x20003000, HANDLER = 0x20004000, VTOR = 0xe000ed08 };
enum { FLASH = 0x10000000, SECTOR = 4096, PAGE = 256, FREE = 0x1fe000 }; /* FREE: the last two sectors */

/* As by BLX, without waiting until the function is ready */
static void call(uint32_t at, uint32_t a, uint32_t with, uint32_t third, uint32_t fourth) {
    CHECK(at & 1);
    uint32_t *x = core()->cpu.x;
    x[0] = a, x[1] = with, x[2] = third, x[3] = fourth;
    x[14] = CODE | 1;
    core()->cpu.pc = at & ~1u;
    play(NH_CPU_BAD_FETCH, at & ~1u);
}
static bool is_back(void) {
    return core()->cpu.pc == CODE && rig_runs();
}
/* rom_func_lookup() of DS 2.8.3: the table and the function that reads it stand at 0x14 and 0x18. */
static uint32_t look_up(const char *code) {
    call(get16(0x18), get16(0x14), (uint32_t)code[0] | (uint32_t)code[1] << 8, 0, 0);
    CHECK(run_until(is_back, NH_MS));
    return core()->cpu.x[0];
}
static uint32_t does(const char *code, uint32_t a, uint32_t with, uint32_t third, uint32_t fourth) {
    call(look_up(code), a, with, third, fourth);
    CHECK(run_until(is_back, 10 * NH_S));
    return core()->cpu.x[0];
}
static nh_time now(void) {
    return bench_now(b);
}
static bool near(double is, double wanted) {
    return is > wanted * 0.97 && is < wanted * 1.03;
}
static void data(uint32_t bytes, uint8_t seed) {
    for (uint32_t i = 0; i < bytes; i++)
        rig_ram()[DATA - RAM + i] = (uint8_t)(i * 7 + seed);
}
static void ready(void) {
    rig_start();
    rig_fast();
    does("IF", 0, 0, 0, 0);
    does("EX", 0, 0, 0, 0);
}

TEST(finds_functions) {
    rig_start();
    CHECK(get(0x10) == 0x0301754d); /* "Mu", 1, and the version of the silicon B2 */
    CHECK(does("P3", 0xf0f00001, 0, 0, 0) == 9);
    CHECK(does("R3", 0x80000001 | 6, 0, 0, 0) == 0xe0000001);
    CHECK(does("L3", 0, 0, 0, 0) == 32 && does("L3", 0x00010000, 0, 0, 0) == 15);
    CHECK(does("T3", 0, 0, 0, 0) == 32 && does("T3", 0x00010000, 0, 0, 0) == 16);
    CHECK(look_up("zz") == 0);
    data(20, 3);
    does("MC", DATA + 100, DATA, 20, 0);
    does("MS", DATA + 104, 0xaa, 4, 0);
    CHECK(!memcmp(rig_ram() + DATA - RAM + 100, rig_ram() + DATA - RAM, 4));
    CHECK(get(DATA + 104) == 0xaaaaaaaa && get(DATA + 108) == get(DATA + 8));
}

/* boot2.c: BBh with 8 clocks for the command, 12 for the address, 4 of nothing and 16 for a word, at half of clk_sys;
 * after flash_enter_cmd_xip() 03h with 8, 24 and 32 at a sixth. A load of a word that was not in the cache took 93 and
 * 411 cycles on a real chip, and 4 when it was (xip_word_two_wires_by_2 and xip_word_by_6 in
 * examples/truth/records/rp2040-exact-silicon-b2.txt). */
TEST(slower_and_back) {
    rig_start();
    CHECK_NEAR(rig_fill(), 93 - 4, 0.1);
    does("IF", 0, 0, 0, 0);
    does("EX", 0, 0, 0, 0);
    does("CX", 0, 0, 0, 0);
    CHECK_NEAR(rig_fill(), 411 - 4, 1.1);
}

/* W25Q16JV 9.6: 45 ms for a sector, 0.4 ms for a page, 150 ms for 64 KB. Programming only makes zeros of ones. */
TEST(erases_and_programs) {
    ready();
    data(2 * PAGE, 1);
    nh_time from = now();
    does("RE", FREE, 2 * SECTOR, 65536, 0xd8);
    CHECK(near((double)(now() - from), 90e-3 * NH_S));
    from = now();
    does("RP", FREE + PAGE, DATA, 2 * PAGE, 0);
    CHECK(near((double)(now() - from), (2 * (0.4e-3 + 8 * 260 * 6 / 125e6)) * NH_S));
    does("FC", 0, 0, 0, 0);
    does("CX", 0, 0, 0, 0);
    CHECK(get8(FLASH + FREE + PAGE - 1) == 0xff);
    for (uint32_t i = 0; i < 2 * PAGE; i++)
        CHECK(get8(FLASH + FREE + PAGE + i) == (uint8_t)(i * 7 + 1));
    CHECK(get8(FLASH + FREE + 3 * PAGE) == 0xff);
    does("EX", 0, 0, 0, 0);
    data(PAGE, 0x55);
    does("RP", FREE + PAGE, DATA, PAGE, 0);
    get(FLASH + FREE + PAGE);
    expect_fault("while SSI is not set to read it");
    does("FC", 0, 0, 0, 0);
    does("CX", 0, 0, 0, 0);
    for (uint32_t i = 0; i < PAGE; i++)
        CHECK_NEAR(get8(FLASH + FREE + PAGE + i), ((i * 7 + 1) & (i * 7 + 0x55) & 0xff), 0);
    does("EX", 0, 0, 0, 0);
    from = now();
    does("RE", 0x1ef000, SECTOR + 65536, 65536, 0xd8);
    CHECK(near((double)(now() - from), 0.195 * NH_S));
}

TEST(refuses) {
    ready();
    does("RE", FREE + 1, SECTOR, 65536, 0xd8);
    expect_fault("multiples of 4096");
    does("RP", FREE, DATA, 100, 0);
    expect_fault("multiples of 256");
    does("RP", FREE, FLASH + 0x1000, PAGE, 0);
    expect_fault("it has to be in RAM");
    does("RE", FREE, 3 * SECTOR, 65536, 0xd8);
    expect_fault("it ends at 0x200000");
    does("CX", 0, 0, 0, 0);
    does("RE", FREE, SECTOR, 65536, 0xd8);
    expect_fault("flash_exit_xip() comes first");
}

/* While the ROM erases, or SSI is set to anything but reading, a handler or a function in the flash is lost. */
TEST(says_who_needs_the_flash) {
    rig_start();
    set(0x18000008, 0); /* SSIENR */
    run_for(5 * NH_MS);
    no_fault();
    core()->cpu.flash_until = 0; /* what the runtime does when the core fetches from there */
    run_for(2 * NH_MS);
    expect_fault("the program needs the flash while SSI is not set to read it");
}

/* An interrupt comes while the ROM erases, and goes back there. */
static uint32_t handler;
static bool in_handler(void) {
    return core()->cpu.pc == handler && rig_runs();
}
TEST(interrupt_from_ram) {
    ready();
    uint32_t erase = look_up("RE");
    for (uint32_t n = 0; n < 48; n++)
        set(HANDLER - 0x1000 + 4 * n, (HANDLER + 4 * n) | 1);
    set(VTOR, HANDLER - 0x1000);
    handler = HANDLER + 4 * 16;
    unreset(BIT(21));
    set(TIMER0_ + INTE, 1);
    set(TIMER0_ + ALARM0, get(TIMER0_ + TIMERAWL) + 1000);
    enable(0);
    nh_time from = now();
    call(erase, FREE, SECTOR, 65536, 0xd8);
    CHECK(!rig_runs());
    CHECK(run_until(in_handler, 2 * NH_MS));
    CHECK(near((double)(now() - from), 1e-3 * NH_S));
    set(TIMER0_ + INTR, 1);
    run_for(NH_MS);
    leave();
    CHECK(rig_runs() && core()->cpu.pc == (erase & ~1u));
    play(NH_CPU_BAD_FETCH, erase & ~1u);
    CHECK(run_until(is_back, 100 * NH_MS));
    CHECK(near((double)(now() - from), 45e-3 * NH_S));
}

/* reset_usb_boot() starts the chip again as a drive, by its watchdog: whoever called it is gone, and no interrupt that
 * the program has let in brings it back. */
TEST(shows_the_drive_for_good) {
    ready();
    unreset(BIT(21));
    set(TIMER0_ + INTE, 1);
    set(TIMER0_ + ALARM0, get(TIMER0_ + TIMERAWL) + 1000);
    enable(0);
    call(look_up("UB"), 0, 0, 0, 0);
    run_for(100 * NH_MS);
    CHECK(!rig_runs());
}

int main(void) {
    RUN(finds_functions);
    RUN(slower_and_back);
    RUN(erases_and_programs);
    RUN(refuses);
    RUN(says_who_needs_the_flash);
    RUN(interrupt_from_ram);
    RUN(shows_the_drive_for_good);
    return verdict();
}
