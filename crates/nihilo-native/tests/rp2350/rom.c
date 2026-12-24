/* rom.c - functions of the ROM as a program finds and calls them. DS 5.4. */
#include "rig.h"

enum { BOOTRAM = 0x400e0000, CODE = 0x10000400, FOR_ARM_SECURE = 4, RAM = 0x20000000 };

/* As by BLX: the program is back when its next instruction would come. */
static uint32_t call(uint32_t at, uint32_t a, uint32_t with, uint32_t third) {
    CHECK(at & 1);
    core()->cpu.x[0] = a;
    core()->cpu.x[1] = with;
    core()->cpu.x[2] = third;
    core()->cpu.x[14] = CODE | 1;
    core()->cpu.pc = at & ~1u;
    play(NH_CPU_BAD_FETCH, at & ~1u);
    CHECK(core()->cpu.pc == CODE);
    return core()->cpu.x[0];
}
static uint32_t look_up(const char *code) {
    return call(get16(0x16), (uint32_t)code[0] | (uint32_t)code[1] << 8, FOR_ARM_SECURE, 0);
}

/* DS table 464 */
TEST(magic) {
    rig_start();
    CHECK((get(0x10) & 0xffffff) == 0x02754d);
    CHECK(get8(0x13) == 4); /* A4 */
    CHECK(get(0x10) == 0x0402754d);
    get(0x100);
    expect_fault("the ROM is read at 0x0100");
}

TEST(finds) {
    rig_start();
    uint32_t reset = look_up("SR"), info = look_up("GS");
    CHECK(reset && info && reset != info);
    CHECK(look_up("ZZ") == 0);
    CHECK((int32_t)call(look_up("RB"), 0, 0, 0) < 0);
    expect_fault("reboot() of the ROM is not modelled");
}

/* DS 5.4.8.17 */
TEST(tells) {
    rig_start();
    uint32_t info = look_up("GS");
    set(RAM + 24, 77);
    CHECK(call(info, RAM, 6, 0x44) == 6);
    CHECK(get(RAM) == 0x44);
    CHECK(get(RAM + 4) == 0);                   /* Arm */
    CHECK((get(RAM + 8) >> 8 & 0xff) == 0);     /* BOOT_TYPE_NORMAL */
    CHECK((get(RAM + 8) >> 16 & 0xff) == 0xfe); /* -2, slot 0 */
    CHECK(get(RAM + 24) == 77);
    CHECK((int32_t)call(info, RAM, 5, 0x44) == -13); /* BOOTROM_ERROR_BUFFER_TOO_SMALL */
    CHECK((int32_t)call(info, RAM + 2, 6, 0x44) == -11);
    /* The package, 60 pins, and 64 bits by which the maker's library knows a board */
    CHECK(call(info, RAM, 9, 1) == 4 && get(RAM) == 1 && get(RAM + 4) == 1 && get(RAM + 8) && get(RAM + 12));
    call(info, RAM, 9, 2);
    expect_fault("what get_sys_info() of the ROM tells");
}

/* DS 5.4.8.2: afterwards no lock is needed for anything, so nobody has one. */
TEST(gives_locks_back) {
    rig_start();
    CHECK(get(BOOTRAM + 0x80c + 4 * 3) == 8);
    CHECK(get(BOOTRAM + 0x80c + 4 * 3) == 0);
    CHECK(get(BOOTRAM + 0x808) == 0xf7);
    call(look_up("SR"), 4, 0, 0);
    CHECK(get(BOOTRAM + 0x808) == 0xff);
}

int main(void) {
    RUN(magic);
    RUN(finds);
    RUN(tells);
    RUN(gives_locks_back);
    return verdict();
}
