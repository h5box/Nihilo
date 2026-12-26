/* pins.c - the pads as the core sees them. DS 2.19, 2.21; what no document says as a real chip has answered,
 * examples/truth/records/rp2040-pins-silicon-b2.txt. */
#include "rig.h"

enum { IRQ_IO_BANK0 = 13, IE = BIT(6), F_SIO = 5, SYNC_BYPASS = 0x4000400c, R_SYSCFG = BIT(18) };

static nh_time cycles(double n) {
    return (nh_time)(n * 1e12 / rig_hertz());
}

static void ready(void) {
    rig_start();
    rig_fast();
    unreset(R_PINS | R_SYSCFG);
    for (int pin = 5; pin < 7; pin++) {
        set(PADS_GPIO(pin), IE);
        set(IO_CTRL(pin), F_SIO);
    }
    bench_wire(b, PIN_GPIO5, NH_LOW);
    bench_wire(b, PIN_GPIO6, NH_LOW);
    run_for(NH_US);
}

/* Read in each of the cycles after the edge: twice what was before, and an edge between them moves nothing sooner. */
TEST(sees_a_level_two_cycles_late) {
    ready();
    bench_wire(b, PIN_GPIO5, NH_HIGH);
    CHECK(!(get(SIO_GPIO_IN) & BIT(5)));
    run_for(cycles(1));
    CHECK(!(get(SIO_GPIO_IN) & BIT(5)));
    bench_wire(b, PIN_GPIO6, NH_HIGH);
    run_for(cycles(1));
    CHECK(!(get(SIO_GPIO_IN) & BIT(5)));
    run_for(cycles(1));
    CHECK((get(SIO_GPIO_IN) & (BIT(5) | BIT(6))) == BIT(5));
    run_for(cycles(1));
    CHECK((get(SIO_GPIO_IN) & (BIT(5) | BIT(6))) == (BIT(5) | BIT(6)));
}

TEST(sees_it_at_once_without_the_flip_flops) {
    ready();
    set(SYNC_BYPASS, BIT(5));
    bench_wire(b, PIN_GPIO5, NH_HIGH);
    bench_wire(b, PIN_GPIO6, NH_HIGH);
    run_for(cycles(1));
    CHECK((get(SIO_GPIO_IN) & (BIT(5) | BIT(6))) == BIT(5));
}

/* DS 2.19.6.1: INOVER is between the pad and all that listen, so SIO as well. */
TEST(sees_what_an_override_makes_of_it) {
    ready();
    bench_wire(b, PIN_GPIO5, NH_HIGH);
    run_for(NH_US);
    set(IO_CTRL(5), F_SIO | 2 << 16); /* low */
    set(IO_CTRL(6), F_SIO | 3 << 16); /* high */
    CHECK((get(SIO_GPIO_IN) & (BIT(5) | BIT(6))) == BIT(6));
    set(IO_CTRL(5), F_SIO | 1 << 16); /* the opposite */
    CHECK(!(get(SIO_GPIO_IN) & BIT(5)));
    set(IO_CTRL(5), F_SIO);
    CHECK(get(SIO_GPIO_IN) & BIT(5));
}

TEST(an_edge_interrupts_three_cycles_later) {
    ready();
    enable(IRQ_IO_BANK0);
    set(IO_INTR0, 0xf << 20);
    set(IO_PROC0_INTE0, BIT(23)); /* EDGE_HIGH of GPIO5 */
    bench_wire(b, PIN_GPIO5, NH_HIGH);
    run_for(cycles(2));
    CHECK(entered() == NO_HANDLER);
    run_for(cycles(2));
    CHECK(entered() == IRQ_IO_BANK0);
    set(IO_INTR0, BIT(23));
    leave();
    CHECK(entered() == NO_HANDLER);
}

int main(void) {
    RUN(sees_a_level_two_cycles_late);
    RUN(sees_it_at_once_without_the_flip_flops);
    RUN(sees_what_an_override_makes_of_it);
    RUN(an_edge_interrupts_three_cycles_later);
    return verdict();
}
