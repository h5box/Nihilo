/* flash.c - keys, erasing, programming, their errors and their time, seen by a program in RAM. RM chapter 5,
 * DS table 46; of the STM32G031 table 44. */
#include "rig.h"

#include <string.h>

#define FLASH_KEYR (FLASH_ACR + 0x08)
#define FLASH_SR (FLASH_ACR + 0x10)
#define FLASH_CR (FLASH_ACR + 0x14)
#define PAGE_BYTES 2048
#define PAGE(n) (0x08000000u + PAGE_BYTES * (n))
enum { EOP = 1, OPERR = 2, PROGERR = 8, PGAERR = 0x20, SIZERR = 0x40, PGSERR = 0x80 };
enum { PG = 1, PER = 2, MER1 = 4 };
#ifdef STM32G031 /* RM0444 3.7.4: CFGBSY as well */
#define BSY (BIT(16) | BIT(18))
#define WORD_LASTS 85.0e-6
#define PAGE_LASTS 22.00e-3
#define WRITES 3.0e-3
#define ALL_LASTS 22.10e-3
enum { IRQ_FLASH = 3 };
#else
#define BSY BIT(16)
#define WORD_LASTS 81.7e-6
#define PAGE_LASTS 22.02e-3
#define WRITES 3.5e-3
#define ALL_LASTS 22.13e-3
enum { IRQ_FLASH = 4 };
#endif
#define STRT BIT(16)
#define LOCKS (BIT(31) | BIT(30))
#define OPTLOCK BIT(30)

static void unlock(void) {
    set(FLASH_KEYR, 0x45670123);
    set(FLASH_KEYR, 0xcdef89ab);
}

static nh_time started_at;
static nh_time lasts(void) {
    CHECK(wait_bits(FLASH_SR, BSY, 0, 100 * NH_MS));
    return bench_now(b) - started_at;
}
static void program(uint32_t at, uint32_t low, uint32_t high) {
    set(at, low);
    CHECK(!(get(FLASH_SR) & BIT(16))); /* one word alone does nothing */
    started_at = bench_now(b);
    set(at + 4, high);
}
static void erase(uint32_t page) {
    set(FLASH_CR, OPTLOCK | PER | page << 3);
    started_at = bench_now(b);
    set_bits(FLASH_CR, STRT);
}

static void open(void) {
    rig_start();
    rig_fast();
    unlock();
}

TEST(keys) {
    rig_start();
    CHECK(get(FLASH_CR) == LOCKS && get(FLASH_SR) == 0);
    set(FLASH_CR, LOCKS | PG);
    expect_fault("locked");
    CHECK(get(FLASH_CR) == LOCKS);
    unlock();
    CHECK(get(FLASH_CR) == OPTLOCK);
    set_bits(FLASH_CR, BIT(31));
    CHECK(get(FLASH_CR) == LOCKS);
    unlock();
    CHECK(get(FLASH_CR) == OPTLOCK);

    rig_start();
    set(FLASH_KEYR, 0xcdef89ab);
    expect_fault("wrong key");
    CHECK(entered() == -13); /* the bus error becomes a hard fault */
    leave();
    set(FLASH_KEYR, 0x45670123);
    expect_fault("wrong key");
    CHECK(entered() == -13);
    CHECK(get(FLASH_CR) == LOCKS);
}

TEST(a_double_word) {
    open();
    set_bits(FLASH_CR, PG);
    program(PAGE(10), 0x11223344, 0x55667788);
    CHECK(get(FLASH_SR) == BSY);
    CHECK_NEAR((double)lasts() / NH_S, WORD_LASTS, 0.2e-6);
    CHECK(get(PAGE(10)) == 0x11223344 && get(PAGE(10) + 4) == 0x55667788);
    CHECK(get(PAGE(10) + 8) == ~0u);
    CHECK(get(FLASH_SR) == 0); /* EOP only with its interrupt, RM 5.7.5 */
    CHECK(rig_stalled() == started_at + (nh_time)(WORD_LASTS * NH_S + 0.5));
}

TEST(a_page) {
    open();
    set_bits(FLASH_CR, PG);
    for (uint32_t i = 0; i < 3; i++) {
        program(PAGE(20 + i), 1, 2);
        lasts();
        program(PAGE(21 + i) - 8, 3, 4);
        lasts();
    }
    clear_bits(FLASH_CR, PG);
    erase(21);
    CHECK(get(FLASH_CR) & STRT);
    double busy = bench_load(b, PIN_VDD);
    CHECK(rig_stalled_amps() == busy);
    CHECK_NEAR((double)lasts() / NH_S, PAGE_LASTS, 1e-6);
    CHECK_NEAR(busy - bench_load(b, PIN_VDD), WRITES, 1e-6);
    CHECK(!(get(FLASH_CR) & STRT));
    for (uint32_t at = PAGE(21); at < PAGE(22); at += 4)
        CHECK(get(at) == ~0u);
    CHECK(get(PAGE(21) - 4) == 4 && get(PAGE(22)) == 1);
}

TEST(everything) {
    open();
    CHECK(get(PAGE(0)) != ~0u);
    set_bits(FLASH_CR, MER1);
    started_at = bench_now(b);
    set_bits(FLASH_CR, STRT);
    CHECK_NEAR((double)lasts() / NH_S, ALL_LASTS, 1e-6);
    CHECK(get(PAGE(0)) == ~0u && get(PAGE(2)) == ~0u);
}

/* RM 5.3.7 */
TEST(mistakes) {
    open();
    set(PAGE(10), 1);
    CHECK(get(FLASH_SR) == PGSERR); /* without PG */
    set_bits(FLASH_CR, PG);
    set(PAGE(10), 1);
    set(FLASH_SR, PGSERR);
    CHECK(get(FLASH_SR) == 0);
    set16(PAGE(10), 1);
    CHECK(get(FLASH_SR) == SIZERR);
    set(PAGE(10), 1); /* an old mistake makes a new one */
    CHECK(get(FLASH_SR) == (SIZERR | PGSERR));
    set(FLASH_SR, SIZERR | PGSERR);
    set(PAGE(10) + 4, 1);
    CHECK(get(FLASH_SR) == PGAERR);
    set(FLASH_SR, PGAERR);
    set(PAGE(10), 1);
    set(PAGE(10) + 12, 1);
    CHECK(get(FLASH_SR) == PGAERR);
    set(FLASH_SR, PGAERR);
    CHECK(get(PAGE(10)) == ~0u);

    program(PAGE(10), 0xfffffff0, ~0u);
    lasts();
    set(PAGE(10), 0);
    set(PAGE(10) + 4, 1);
    CHECK(get(FLASH_SR) == PROGERR);
    CHECK(get(PAGE(10)) == 0xfffffff0);
    set(FLASH_SR, PROGERR);
    program(PAGE(10), 0, 0); /* the exception */
    lasts();
    CHECK(get(FLASH_SR) == 0 && get(PAGE(10)) == 0 && get(PAGE(10) + 4) == 0);

    set(FLASH_CR, OPTLOCK | PG | PER | 10 << 3);
    set_bits(FLASH_CR, STRT);
    CHECK(get(FLASH_SR) == PGSERR);
    set(FLASH_SR, PGSERR);
    set(FLASH_CR, OPTLOCK);
    set_bits(FLASH_CR, STRT);
    expect_fault("unpredictable");
}

TEST(interrupts) {
    open();
    enable(IRQ_FLASH);
    set_bits(FLASH_CR, PG | BIT(24) | BIT(25));
    program(PAGE(10), 1, 2);
    CHECK(entered() == NO_HANDLER);
    lasts();
    CHECK(entered() == IRQ_FLASH && get(FLASH_SR) == EOP);
    set(FLASH_SR, EOP);
    leave();
    CHECK(entered() == NO_HANDLER);
    set8(PAGE(10), 1);
    CHECK(entered() == IRQ_FLASH && get(FLASH_SR) == (SIZERR | OPERR));
    set(FLASH_SR, OPERR | SIZERR);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* What a program may not do meanwhile */
TEST(busy) {
    open();
    set_bits(FLASH_CR, PG);
    program(PAGE(10), 1, 2);
    set(PAGE(10) + 8, 1);
    expect_fault("while it is busy");
    set(FLASH_CR, OPTLOCK);
    expect_fault("while the flash is busy");
    CHECK(lasts() && get(PAGE(10)) == 1);
}

/* RM 5.3.5: nothing is promised about what a loss of the supply leaves; here it is neither. */
TEST(broken_off) {
    open();
    set_bits(FLASH_CR, PG);
    program(PAGE(10), 0x11223344, 0x55667788);
    lasts();
    program(PAGE(12), 0x11223344, 0x55667788);
    run_for(40 * NH_US);
    rig_off();
    run_for(NH_MS);
    rig_on();
    CHECK(get(FLASH_CR) == LOCKS && get(FLASH_SR) == 0);
    CHECK(get(PAGE(10)) == 0x11223344 && get(PAGE(10) + 4) == 0x55667788);
    uint32_t torn = get(PAGE(12));
    CHECK(torn != 0x11223344 && torn != ~0u && (torn & 0x11223344) == 0x11223344);
    unlock();
    erase(10);
    run_for(20 * NH_MS);
    rig_off();
    run_for(NH_MS);
    rig_on();
    torn = get(PAGE(10));
    CHECK(torn != 0x11223344 && torn != ~0u && (torn & 0x11223344) == 0x11223344);
}

/* RM 5.3.5 */
TEST(low_voltage) {
    rig_start();
    set_bits(RCC_APB1ENR, BIT(28));
    set(FLASH_ACR, 0x701);
    set(PWR_CR1, 2 << 9);
    run_for(NH_MS);
    unlock();
    erase(10);
    expect_fault("range 2");
}

/* 08-16: RM0440 5.7.6 / RM0444 3.7.5 — OPTLOCK (bit 30) is set-only (`rs`), so writing 0 is a no-op.
 * Mirrors embassy-stm32 src/flash/v4.rs (writes PER|PNB and PG with bit 30 = 0). */
TEST(optlock_is_set_only) {
    open();
    set(FLASH_CR, PER | 10 << 3);
    CHECK(get(FLASH_CR) == (OPTLOCK | PER | 10 << 3));
    started_at = bench_now(b);
    set(FLASH_CR, PER | 10 << 3 | STRT);
    CHECK(lasts() > 0);
    CHECK(get(PAGE(10)) == ~0u);
    set(FLASH_CR, PG);
    CHECK(get(FLASH_CR) == (OPTLOCK | PG));
    program(PAGE(10), 0xdeadbeef, 0xcafebabe);
    CHECK(lasts() > 0);
    CHECK(get(PAGE(10)) == 0xdeadbeef && get(PAGE(10) + 4) == 0xcafebabe);
    set(FLASH_CR, BIT(31));
    CHECK(get(FLASH_CR) == LOCKS);
}

int main(void) {
    RUN(keys);
    RUN(a_double_word);
    RUN(a_page);
    RUN(everything);
    RUN(mistakes);
    RUN(interrupts);
    RUN(busy);
    RUN(broken_off);
    RUN(low_voltage);
    RUN(optlock_is_set_only);
    return verdict();
}
