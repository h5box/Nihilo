/* sio.c - what belongs to the core alone: the divider and the locks. DS 2.3.1. */
#include "rig.h"

enum {
    FIFO_ST = 0xd0000050u,
    FIFO_RD = 0xd0000058u,
    SPINLOCK_ST = 0xd000005cu,
    UDIVIDEND = 0xd0000060u,
    UDIVISOR = 0xd0000064u,
    SDIVIDEND = 0xd0000068u,
    SDIVISOR = 0xd000006cu,
    QUOTIENT = 0xd0000070u,
    REMAINDER = 0xd0000074u,
    DIV_CSR = 0xd0000078u,
    READY = 1,
    DIRTY = 2,
};
#define SPINLOCK(n) (0xd0000100u + 4 * (n))

static nh_time cycles(double n) {
    return (nh_time)(n * 1e12 / rig_hertz());
}

/* C divides as the DS says: towards 0, and the rest has the sign of the dividend. */
TEST(divides) {
    rig_start();
    rig_fast();
    static const int32_t rows[][2] = {{100, 7}, {-100, 7}, {100, -7}, {-100, -7}, {0, 5}, {2147483647, 1}, {-1, 65536}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        int32_t n = rows[i][0], d = rows[i][1];
        set(SDIVIDEND, (uint32_t)n);
        set(SDIVISOR, (uint32_t)d);
        run_for(cycles(9));
        CHECK(get(REMAINDER) == (uint32_t)(n % d) && get(QUOTIENT) == (uint32_t)(n / d));
        set(UDIVIDEND, (uint32_t)n);
        set(UDIVISOR, (uint32_t)d);
        run_for(cycles(9));
        CHECK(get(REMAINDER) == (uint32_t)n % (uint32_t)d && get(QUOTIENT) == (uint32_t)n / (uint32_t)d);
    }
}

/* DS 2.3.1.5: 8 cycles, READY tells, DIRTY falls when the quotient is read */
TEST(says_when_it_is_ready) {
    rig_start();
    rig_fast();
    set(UDIVIDEND, 1000);
    set(UDIVISOR, 3);
    CHECK(get(DIV_CSR) == DIRTY);
    run_for(cycles(9));
    CHECK(get(DIV_CSR) == (DIRTY | READY));
    CHECK(get(REMAINDER) == 1 && get(DIV_CSR) == (DIRTY | READY));
    CHECK(get(QUOTIENT) == 333 && get(DIV_CSR) == READY);
    /* What an interrupt puts back is no division. */
    set(QUOTIENT, 17);
    set(REMAINDER, 4);
    CHECK(get(DIV_CSR) == (DIRTY | READY) && get(REMAINDER) == 4 && get(QUOTIENT) == 17);
}

TEST(says_who_reads_too_early) {
    rig_start();
    rig_fast();
    set(UDIVIDEND, 1000);
    set(UDIVISOR, 3);
    get(QUOTIENT);
    expect_fault("a result of the divider is read");
}

/* DS 2.3.1.3 */
TEST(locks) {
    rig_start();
    CHECK(get(SPINLOCK(5)) == BIT(5) && get(SPINLOCK(5)) == 0);
    CHECK(get(SPINLOCK(31)) == BIT(31) && get(SPINLOCK_ST) == (BIT(5) | BIT(31)));
    set(SPINLOCK(5), 0);
    CHECK(get(SPINLOCK_ST) == BIT(31) && get(SPINLOCK(5)) == BIT(5));
}

/* DS 2.3.1.4: nobody has written, and reading is an error that interrupts until ST is written. */
TEST(reads_an_empty_fifo) {
    rig_start();
    enum { IRQ_SIO_PROC0 = 15, ROE = 8 };
    enable(IRQ_SIO_PROC0);
    CHECK((get(FIFO_ST) & (1 | ROE)) == 0);
    get(FIFO_RD);
    CHECK(get(FIFO_ST) & ROE && entered() == IRQ_SIO_PROC0);
    set(FIFO_ST, ~0u);
    CHECK((get(FIFO_ST) & ROE) == 0);
    leave();
    CHECK(entered() == NO_HANDLER);
}

int main(void) {
    RUN(divides);
    RUN(says_when_it_is_ready);
    RUN(says_who_reads_too_early);
    RUN(locks);
    RUN(reads_an_empty_fifo);
    return verdict();
}
