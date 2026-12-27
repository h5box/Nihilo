/* can_fd.c - what CAN1 of an AT32M416 has more: frames of CAN FD, RM 22.1.3 and 22.3.10 */
#include "rig.h"

#include <string.h>

enum { ACTIME = 0x04, FDTIME = 0x08, LBTCFG = 0x10, STS = 0x14, CTRLSTAT = 0x28, RBUF = 0x70, TBUF = 0xcc };
enum { RESET = BIT(7), TPE = BIT(12), LBMI = BIT(5), FDF = BIT(17), BRS = BIT(18), PORT = NH_CHIP_PORT + 4 };

/* 1 Mbit/s in 180 quanta; 8 Mbit/s are 22.5 of them, so 7.826 Mbit/s in 23 */
static void start(uint32_t fast) {
    rig_start();
    rig_fast();
    set_bits(CRM_APB1EN, BIT(25));
    set(CRM_PICLKS, 2 << 24);
    bench_wire(b, PIN_PB8, NH_HIGH);
    pin_function(B, 8, 9);
    pin_function(B, 9, 9);
    set(CAN1 + ACTIME, 133u | 44u << 16 | 44u << 24);
    set(CAN1 + FDTIME, fast);
    set(CAN1 + CTRLSTAT, get(CAN1 + CTRLSTAT) & ~(uint32_t)RESET);
    run_for(12 * NH_US);
}

TEST(fast_data) {
    start(15u | 5u << 16 | 5u << 24);
    set(CAN1 + TBUF, 0x123 << 18);
    set(CAN1 + TBUF + 4, FDF | BRS | 15);
    for (uint32_t i = 0; i < 16; i++)
        set(CAN1 + TBUF + 16 + 4 * i, 0x01010101u * i);
    set_bits(CAN1 + CTRLSTAT, TPE);
    const nh_msg *m = bench_sending(b, PORT);
    CHECK(m && m->flags == NH_FD && m->length == 64 && m->bit_ps == 1000000 && m->data[63] == 15);
    CHECK_NEAR(m->fast_ps, 23e12 / 180e6, 2);
    CHECK(bench_listens(b, PORT)->flags == NH_FD && bench_listens(b, PORT)->fast_ps == m->fast_ps);
    nh_msg back = *m;
    bench_over(b, PORT, true);
    back.length = 48;
    bench_tell(b, PORT, &back);
    CHECK(get(CAN1 + RBUF + 4) == (FDF | BRS | 14) && get(CAN1 + RBUF + 16 + 44) == 0x0b0b0b0b);
    /* 64 bytes inside the chip, ISO 11898-1: 17 + 12 slow bits and the pause; 5 + 512 + 4 + 21 fast ones and those
     * that are stuffed in, with 16 zeros in a row at the beginning */
    set_bits(CAN1 + CTRLSTAT, LBMI);
    set(CAN1 + STS, ~0u);
    set_bits(CAN1 + CTRLSTAT, TPE);
    run_for((29 * 1000 + 542 * 128) * NH_NS);
    CHECK(get(CAN1 + CTRLSTAT) & TPE);
    run_for((4 * 1000 + 110 * 128) * NH_NS);
    CHECK(!(get(CAN1 + CTRLSTAT) & TPE));
}

TEST(limits) {
    start(13u | 5u << 16 | 5u << 24); /* 21 quanta */
    set(CAN1 + TBUF, 0);
    set(CAN1 + TBUF + 4, FDF | BRS);
    set_bits(CAN1 + CTRLSTAT, TPE);
    expect_fault("8 Mbit/s is the most");
    start(15u | 5u << 16 | 5u << 24);
    set(CAN1 + TBUF, 0);
    set(CAN1 + TBUF + 4, FDF | BIT(20));
    set_bits(CAN1 + CTRLSTAT, TPE);
    expect_fault("rejects a remote frame of CAN FD");
}

int main(void) {
    RUN(fast_data);
    RUN(limits);
    return verdict();
}
