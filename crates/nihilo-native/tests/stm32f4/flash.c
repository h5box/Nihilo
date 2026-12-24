/* flash.c - keys, erasing, programming, their errors and their time, seen by a program in RAM. RM chapter 3,
 * DS tables 39 and 40. */
#include "rig.h"

#define FLASH_KEYR (FLASH_ACR + 0x04)
#define FLASH_SR (FLASH_ACR + 0x0c)
#define FLASH_CR (FLASH_ACR + 0x10)
enum { EOP = 1, OPERR = 2, PGPERR = 0x40, PGSERR = 0x80 };
enum { PG = 1, SER = 2, MER = 4, X8 = 0, X16 = 1 << 8, X32 = 2 << 8, X64 = 3 << 8 };
enum { IRQ_FLASH = 4 };
#define BSY BIT(16)
#define STRT BIT(16)
#define LOCK BIT(31)

/* RM table 5 */
static const uint32_t sectors[] = {0x08000000, 0x08004000, 0x08008000, 0x0800c000, 0x08010000, 0x08020000, 0x08040000,
                                   0x08060000, 0x08080000, 0x080a0000, 0x080c0000, 0x080e0000, 0x08100000};
#define PLACE sectors[10]

static void unlock(void) {
    set(FLASH_KEYR, 0x45670123);
    set(FLASH_KEYR, 0xcdef89ab);
}
static void open(void) {
    rig_start();
    rig_fast();
    unlock();
}

static nh_time started_at;
static double lasts(void) {
    CHECK(get(FLASH_SR) & BSY);
    nh_time end = rig_stalled();
    run_to(end - NH_NS);
    CHECK(get(FLASH_SR) & BSY);
    run_to(end);
    CHECK(!(get(FLASH_SR) & BSY));
    return (double)(end - started_at) / NH_S;
}
static double program(uint32_t at, uint32_t value) {
    started_at = bench_now(b);
    set(at, value);
    return lasts();
}
static void erase(uint32_t sector, uint32_t size) {
    set(FLASH_CR, size | SER | sector << 3);
    started_at = bench_now(b);
    set_bits(FLASH_CR, STRT);
}

TEST(keys) {
    rig_start();
    CHECK(get(FLASH_CR) == LOCK && get(FLASH_SR) == 0);
    set(FLASH_CR, PG);
    expect_fault("locked");
    unlock();
    CHECK(get(FLASH_CR) == 0);
    set(FLASH_CR, LOCK);
    CHECK(get(FLASH_CR) == LOCK);
    unlock();
    CHECK(get(FLASH_CR) == 0);
    rig_start();
    set(FLASH_KEYR, 0xcdef89ab);
    expect_fault("wrong key");
    CHECK(entered() == -13); /* the bus error becomes a hard fault */
    leave();
    set(FLASH_KEYR, 0x45670123);
    expect_fault("wrong key");
    CHECK(entered() == -13 && get(FLASH_CR) == LOCK);
}

TEST(all_widths) {
    open();
    set(FLASH_CR, X32 | PG);
    CHECK_NEAR(program(PLACE, 0x11223344), 16e-6, 1e-9);
    CHECK(get(PLACE) == 0x11223344 && get(PLACE + 4) == ~0u && get(FLASH_SR) == 0);
    /* Ones can become zeros at any time. */
    program(PLACE, 0xffff0000);
    CHECK(get(PLACE) == 0x11220000);
    set(FLASH_CR, X16 | PG);
    set16(PLACE + 6, 0x5566);
    lasts();
    set(FLASH_CR, X8 | PG);
    set8(PLACE + 5, 0x77);
    lasts();
    CHECK(get(PLACE + 4) == 0x556677ff);
}

TEST(every_sector) {
    static const double seconds[3][3] = {{0.4, 0.3, 0.25}, {1.2, 0.7, 0.55}, {2, 1.3, 1}};
    for (uint32_t n = 0; n < 12; n++) {
        open();
        set(FLASH_CR, X32 | PG);
        uint32_t from = sectors[n], to = sectors[n + 1], kind = n < 4 ? 0 : n == 4 ? 1 : 2;
        if (n)
            program(from - 4, 1);
        program(from, 2);
        program(to - 4, 3);
        if (n < 11)
            program(to, 4);
        erase(n, (n % 3) << 8);
        CHECK(get(FLASH_CR) & STRT);
        CHECK_NEAR(lasts(), seconds[kind][n % 3], 1e-6);
        CHECK(!(get(FLASH_CR) & STRT));
        CHECK(get(from) == ~0u && get(to - 4) == ~0u);
        CHECK((!n || get(from - 4) == 1) && (n == 11 || get(to) == 4));
    }
    open();
    set(FLASH_CR, X32 | SER | 12 << 3 | STRT);
    expect_fault("there are only 12");
}

TEST(everything) {
    open();
    CHECK(get(sectors[0]) != ~0u);
    set(FLASH_CR, X32 | MER);
    started_at = bench_now(b);
    set_bits(FLASH_CR, STRT);
    CHECK_NEAR(lasts(), 8, 1e-6);
    CHECK(get(sectors[0]) == ~0u);
}

/* RM 3.6.4 */
TEST(mistakes) {
    open();
    set(PLACE, 1);
    CHECK(get(FLASH_SR) == PGSERR); /* without PG */
    set(FLASH_SR, PGSERR);
    set(FLASH_CR, X8 | PG);
    set(PLACE, 1);
    CHECK(get(FLASH_SR) == PGPERR);
    set(FLASH_SR, PGPERR);
    CHECK(get(FLASH_SR) == 0 && get(PLACE) == ~0u);
    set(FLASH_CR, STRT);
    expect_fault("unpredictable");
    set(FLASH_CR, X64 | PG);
    set(PLACE, 1);
    expect_fault("64 bits at a time");
}

TEST(interrupts) {
    open();
    enable(IRQ_FLASH);
    set(FLASH_CR, X32 | PG | BIT(24) | BIT(25));
    set(PLACE, 1);
    CHECK(entered() == NO_HANDLER);
    run_for(20 * NH_US);
    CHECK(entered() == IRQ_FLASH && get(FLASH_SR) == EOP);
    set(FLASH_SR, EOP);
    leave();
    CHECK(entered() == NO_HANDLER);
    set8(PLACE, 1);
    CHECK(entered() == IRQ_FLASH && get(FLASH_SR) == (PGPERR | OPERR));
    set(FLASH_SR, OPERR | PGPERR);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* What a program may not do meanwhile */
TEST(busy) {
    open();
    set(FLASH_CR, X32 | PG);
    started_at = bench_now(b);
    set(PLACE, 1);
    set(PLACE + 4, 1);
    expect_fault("while it is busy");
    set(FLASH_CR, 0);
    expect_fault("while the flash is busy");
    lasts();
    CHECK(get(PLACE) == 1 && get(PLACE + 4) == ~0u);
}

/* RM 3.6: nothing is promised about what a loss of the supply leaves; here it is neither. */
TEST(broken_off) {
    open();
    set(FLASH_CR, X32 | PG);
    program(PLACE, 0x11223344);
    set(PLACE + 4, 0x11223344);
    run_for(8 * NH_US);
    rig_off();
    run_for(NH_MS);
    rig_on();
    CHECK(get(FLASH_CR) == LOCK && get(FLASH_SR) == 0 && get(PLACE) == 0x11223344);
    uint32_t torn = get(PLACE + 4);
    CHECK(torn != 0x11223344 && torn != ~0u && (torn & 0x11223344) == 0x11223344);
    unlock();
    erase(10, X32);
    run_for(900 * NH_MS);
    rig_off();
    run_for(NH_MS);
    rig_on();
    torn = get(PLACE);
    CHECK(torn != 0x11223344 && torn != ~0u && (torn & 0x11223344) == 0x11223344);
}

/* RM table 13 */
TEST(low_voltage) {
    rig_start();
    bench_volts(b, PIN_VDD, 2.4);
    unlock();
    erase(10, X16);
    lasts();
    erase(10, X32);
    expect_fault("32 bits at a time, which needs 2.7 V");
}

int main(void) {
    RUN(keys);
    RUN(all_widths);
    RUN(every_sector);
    RUN(everything);
    RUN(mistakes);
    RUN(interrupts);
    RUN(busy);
    RUN(broken_off);
    RUN(low_voltage);
    return verdict();
}
