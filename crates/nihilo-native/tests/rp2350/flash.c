/* flash.c - what programs do with the flash through the ROM, DS 5.4.8, as the SDK does it: disconnect, erase or
 * program, empty the cache, call the function that sets up fast reading again. */
#include "rig.h"
#include <string.h>

enum { CODE = 0x20001000, FOR_ARM_SECURE = 4, FOR_DATA = 64, RAM = 0x20000000, COPY = 0x20002000, DATA = 0x20003000 };
enum { FLASH = 0x10000000, SECTOR = 4096, PAGE = 256, FREE = 0x1fe000 }; /* FREE: the last two sectors */
enum { QMI = 0x400d0000, BOOTRAM = 0x400e0000, VTOR = 0xe000ed08, ALARMS = 0x400b0000, HANDLER = 0x20004000 };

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
static uint32_t look_up(const char *code) {
    call(get16(0x16), (uint32_t)code[0] | (uint32_t)code[1] << 8, FOR_ARM_SECURE, 0, 0);
    CHECK(is_back());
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

/* DS 5.4.8.3 and 12.14.6: command EBh at a third of clk_sys after the start, 03h at a twelfth after flash_exit_xip() */
TEST(slower_and_back) {
    rig_start();
    CHECK(rig_fill() == 108);
    CHECK((get(QMI + 0x0c) & 0xff) == 3);
    CHECK(get(QMI + 0x10) == 0x492a8 && (get(QMI + 0x14) & 0xff) == 0xeb);
    does("IF", 0, 0, 0, 0);
    does("EX", 0, 0, 0, 0);
    CHECK(rig_fill() == 12 * (8 + 24 + 64));
    CHECK(get(QMI + 0x10) == 0x1000 && (get(QMI + 0x14) & 0xff) == 3);
    does("FC", 0, 0, 0, 0);
    for (uint32_t i = 0; i < 256; i += 4)
        set(COPY + i, get(BOOTRAM + i));
    core()->cpu.x[14] = CODE | 1;
    core()->cpu.pc = COPY;
    play(NH_CPU_ILLEGAL, 0xde00);
    CHECK(is_back() && rig_fill() == 108);
    does("XM", 0, 6, 0, 0);
    CHECK(rig_fill() == 6 * 96);
    no_fault();
    set(COPY + 8, 0); /* no copy any more */
    core()->cpu.pc = COPY;
    play(NH_CPU_ILLEGAL, 0xde00);
    expect_fault("");
}

/* W25Q16JV 9.6: 45 ms for a sector, 0.4 ms for a page. Programming only makes zeros of ones. */
TEST(erases_and_programs) {
    rig_start();
    rig_fast();
    data(2 * PAGE, 1);
    does("EX", 0, 0, 0, 0);
    nh_time from = now();
    does("RE", FREE, 2 * SECTOR, 65536, 0xd8);
    CHECK(near((double)(now() - from), 90e6 / 1e9 * NH_S));
    from = now();
    does("RP", FREE + PAGE, DATA, 2 * PAGE, 0);
    CHECK(near((double)(now() - from), (2 * (0.4e-3 + 8 * 260 * 12 / 150e6)) * NH_S));
    CHECK(get8(FLASH + FREE + PAGE - 1) == 0xff);
    for (uint32_t i = 0; i < 2 * PAGE; i++)
        CHECK(get8(FLASH + FREE + PAGE + i) == (uint8_t)(i * 7 + 1));
    CHECK(get8(FLASH + FREE + 3 * PAGE) == 0xff);
    data(PAGE, 0x55);
    does("RP", FREE + PAGE, DATA, PAGE, 0);
    for (uint32_t i = 0; i < PAGE; i++)
        CHECK(get8(FLASH + FREE + PAGE + i) == ((uint8_t)(i * 7 + 1) & (uint8_t)(i * 7 + 0x55)));
    does("RE", FREE, SECTOR, 65536, 0xd8);
    CHECK(get(FLASH + FREE + PAGE) == ~0u);
}

/* 9.6: 150 ms for 64 KB, which is why the SDK names that command */
TEST(erases_blocks) {
    rig_start();
    rig_fast();
    nh_time from = now();
    does("RE", 0x1ef000, SECTOR + 65536, 65536, 0xd8);
    CHECK(near((double)(now() - from), 0.195 * NH_S));
}

TEST(refuses) {
    rig_start();
    does("RE", FREE + 1, SECTOR, 65536, 0xd8);
    expect_fault("multiples of 4096");
    does("RP", FREE, DATA, 100, 0);
    expect_fault("multiples of 256");
    does("RP", FREE, FLASH + 0x1000, PAGE, 0);
    expect_fault("it has to be in RAM");
    does("RE", FREE, 3 * SECTOR, 65536, 0xd8);
    expect_fault("it ends at 0x200000");
    set(FLASH + FREE, 0);
    expect_fault("only through the functions of the ROM");
}

/* An interrupt comes while the ROM erases, and goes back there. */
static uint32_t alarm_in(uint32_t microseconds) {
    for (uint32_t n = 0; n < 68; n++)
        set(HANDLER - 0x1000 + 4 * n, (HANDLER + 4 * n) | 1);
    set(VTOR, HANDLER - 0x1000);
    set(ALARMS + 0x40, 1);                                 /* INTE */
    set(ALARMS + 0x10, get(ALARMS + 0x28) + microseconds); /* ALARM0 */
    enable(0);
    return HANDLER + 4 * 16;
}
static uint32_t alarm_soon(void) {
    return alarm_in(1000);
}
static uint32_t handler;
/* The core comes back from it, and executes where it was. */
static void leave_to(uint32_t function) {
    leave();
    CHECK(rig_runs() && core()->cpu.pc == (function & ~1u));
    play(NH_CPU_BAD_FETCH, function & ~1u);
}
static bool in_handler(void) {
    return core()->cpu.pc == handler && rig_runs();
}
TEST(interrupt_from_ram) {
    rig_start();
    rig_fast();
    uint32_t erase = look_up("RE");
    handler = alarm_soon();
    nh_time from = now();
    call(erase, FREE, SECTOR, 65536, 0xd8);
    CHECK(!rig_runs());
    CHECK(run_until(in_handler, 2 * NH_MS));
    CHECK(near((double)(now() - from), 1e-3 * NH_S));
    CHECK(core()->cpu.flash_until > now());
    set(ALARMS + 0x3c, 1);
    run_for(NH_MS);
    leave_to(erase);
    CHECK(!rig_runs());
    /* It waits there for what is left, and does not begin again. */
    CHECK(run_until(is_back, 100 * NH_MS));
    CHECK(near((double)(now() - from), 45e-3 * NH_S));
    CHECK(get(FLASH + FREE) == ~0u);
}
/* The flash is ready before the handler is. */
TEST(long_interrupt) {
    rig_start();
    rig_fast();
    uint32_t erase = look_up("RE");
    handler = alarm_soon();
    call(erase, FREE, SECTOR, 65536, 0xd8);
    CHECK(run_until(in_handler, 2 * NH_MS));
    set(ALARMS + 0x3c, 1);
    run_for(60 * NH_MS);
    leave_to(erase);
    CHECK(run_until(is_back, NH_MS));
}
/* varm_generic_flash.c: flash_exit_xip() waits 50 us twice. An interrupt comes in between and takes its time on top. */
TEST(interrupt_while_the_rom_waits) {
    rig_start();
    rig_fast();
    double alone = (2 * 50 * 92 + 84 * 12) / 150e6 * NH_S;
    uint32_t disconnect = look_up("EX");
    nh_time from = now();
    call(disconnect, 0, 0, 0, 0);
    CHECK(!rig_runs());
    CHECK(run_until(is_back, NH_MS));
    CHECK(near((double)(now() - from), alone));
    handler = alarm_in(30);
    from = now();
    call(disconnect, 0, 0, 0, 0);
    CHECK(run_until(in_handler, NH_MS));
    CHECK(now() - from < 32 * NH_US);
    set(ALARMS + 0x3c, 1);
    run_for(200 * NH_US);
    leave_to(disconnect);
    CHECK(!rig_runs());
    CHECK(run_until(is_back, NH_MS));
    CHECK(near((double)(now() - from), alone + 200 * NH_US));
}
/* What the runtime says when the handler needs the flash, see nh_flash_waits() */
TEST(interrupt_from_flash) {
    rig_start();
    rig_fast();
    uint32_t erase = look_up("RE");
    handler = alarm_soon();
    call(erase, FREE, SECTOR, 65536, 0xd8);
    CHECK(run_until(in_handler, 2 * NH_MS));
    core()->cpu.flash_until = 0;
    run_for(50 * NH_MS);
    expect_fault("an interrupt needs the flash while that erases");
}
TEST(vectors_in_flash) {
    rig_start();
    rig_fast();
    uint32_t erase = look_up("RE");
    alarm_soon();
    set(VTOR, FLASH);
    call(erase, FREE, SECTOR, 65536, 0xd8);
    run_for(2 * NH_MS);
    expect_fault("while it erases or programs: a bus error");
}

/* Of a sector that has lost its supply in the middle some bits are ones and some are not. */
TEST(supply_fails) {
    rig_start();
    rig_fast();
    data(PAGE, 0);
    does("RP", FREE, DATA, PAGE, 0);
    uint32_t erase = look_up("RE");
    call(erase, FREE, SECTOR, 65536, 0xd8);
    run_for(5 * NH_MS);
    rig_off();
    rig_on();
    uint32_t erased = 0, kept = 0;
    for (uint32_t i = 0; i < PAGE; i++) {
        uint8_t is = get8(FLASH + FREE + i), was = (uint8_t)(i * 7);
        CHECK((is & was) == was);
        erased += is != was;
        kept += is != 0xff;
    }
    CHECK(erased > 0 && kept > 0);
    run_for(100 * NH_MS);
    CHECK(rig_runs());
}

/* DS 5.4.8.8 */
TEST(checked) {
    rig_start();
    rig_fast();
    data(PAGE, 3);
    enum { SECURE = 0x100, PROGRAM = 0x10000, READ = 0x20000, RUNTIME = 1 };
    CHECK(does("FO", SECURE, FLASH + FREE, SECTOR, 0) == 0);
    CHECK(does("FO", SECURE | PROGRAM | RUNTIME, FLASH + FREE, PAGE, DATA) == 0);
    CHECK(does("FO", SECURE | READ, FLASH + FREE + 1, 5, DATA + 0x800) == 0);
    for (uint32_t i = 0; i < 5; i++)
        CHECK(get8(DATA + 0x800 + i) == (uint8_t)((i + 1) * 7 + 3));
    CHECK((int32_t)does("FO", SECURE | PROGRAM, FLASH + FREE + 1, PAGE, DATA) == -11);
    CHECK((int32_t)does("FO", 0, FLASH + FREE, SECTOR, 0) == -5);
    CHECK((int32_t)does("FO", SECURE | 0x30000, FLASH + FREE, SECTOR, 0) == -5);
    CHECK((int32_t)does("FO", SECURE | RUNTIME, 0, SECTOR, 0) == -10);
    CHECK((int32_t)does("FO", SECURE, 0, SECTOR, 0) == -4);
    get(BOOTRAM + 0x80c + 4 * 7); /* from now on the lock for the flash is needed */
    CHECK((int32_t)does("FO", SECURE, FLASH + FREE, SECTOR, 0) == -19);
    get(BOOTRAM + 0x80c + 4);
    CHECK(does("FO", SECURE, FLASH + FREE, SECTOR, 0) == 0);
    CHECK(does("FA", FLASH + 0x1234, 0, 0, 0) == FLASH + 0x1234);
    CHECK((int32_t)does("FA", RAM, 0, 0, 0) == -10);
}

/* What the SDK saves and restores: the second window of QMI, the pads, the size that boot RAM tells */
TEST(saved_and_restored) {
    rig_start();
    static const uint32_t kept[] = {0x400d0020, 0x400d0024, 0x400d0028, 0x40040004, 0x40040014};
    for (uint32_t i = 0; i < sizeof kept / sizeof kept[0]; i++)
        set(kept[i], get(kept[i]));
    call(get16(0x16), 'F' | 'D' << 8, FOR_DATA, 0, 0);
    uint32_t info = get(get(core()->cpu.x[0]));
    CHECK((info >> 8 & 15) == 12 && (info >> 12 & 15) == 0); /* 16 MB, nothing */
    for (uint32_t a = 0x1bffc001; a < 0x1c000000; a += 8)
        set8(a, 0);
    no_fault();
    set(0x40040004, 0);
    expect_fault("PADS_QSPI");
    get(QMI);
    expect_fault("direct mode");
    set(QMI + 0x34, 0);
    expect_fault("address translation");
}

int main(void) {
    RUN(slower_and_back);
    RUN(erases_and_programs);
    RUN(erases_blocks);
    RUN(refuses);
    RUN(interrupt_from_ram);
    RUN(long_interrupt);
    RUN(interrupt_while_the_rom_waits);
    RUN(interrupt_from_flash);
    RUN(vectors_in_flash);
    RUN(supply_fails);
    RUN(checked);
    RUN(saved_and_restored);
    return verdict();
}
