/* pins.c - what the buses answer, pads, and the lines of EXTI. RM chapters 2, 9, 10 and 15. */
#include "rig.h"

enum { EXTI0 = 6, EXTI1 = 7, EXTI9_5 = 23, EXTI15_10 = 40 };

/* RM 7.2.17, and what the model does not have */
TEST(blocks_that_do_not_answer) {
    rig_start();
    CHECK(get(ODR(B)) == 0);
    expect_fault("GPIOB is used while its clock is off");
    set(ODR(B), 1);
    expect_fault("GPIOB is used while its clock is off");
    set(RCC_AHB2ENR, 2);
    set(ODR(B), 1);
    CHECK(get(ODR(B)) == 1);
    set(RCC_AHB2RSTR, 2);
    get(ODR(B));
    expect_fault("held in reset");
    set(RCC_AHB2RSTR, 0);
    CHECK(get(ODR(B)) == 0);
    get(0x40015400);
    expect_fault("SAI1 is not modelled");
    get(0x40009000);
    CHECK(entered() == -13);
    expect_fault("nothing at the address 0x40009000");
    CHECK(get(0xe000ed38) == 0x40009000); /* BFAR */
}

TEST(memory) {
    rig_start();
    for (uint32_t at = 0; at < RAM_END - 0x20000000; at += 0x7fc)
        set(0x20000000 + at, 0xa5000000 + at);
    for (uint32_t at = 0; at < RAM_END - 0x20000000; at += 0x7fc)
        CHECK(get(0x20000000 + at) == 0xa5000000 + at);
    /* RM 2.4: CCM SRAM at both of its addresses */
    set(0x10000004, 0x01020304);
    CHECK(get(CCM_AGAIN + 4) == 0x01020304);
    CHECK(get8(CCM_AGAIN + 6) == 0x02 && get16(CCM_AGAIN + 4) == 0x0304);
    CHECK(get(0x08000000) == get(0) && get(0) == 0x20005800);
    /* RM 2.3: bit 5 of the byte at 0x20000300 */
    set(0x20000300, 0);
    set(0x22006014, 1);
    CHECK(get(0x20000300) == 0x20 && get(0x22006014) == 1);
    set(0x22006014, 0);
    CHECK(get(0x20000300) == 0);
    set(0x42000000 + 0x2104c * 32 + 4 * 2, 1); /* the clock of port C */
    CHECK(get(RCC_AHB2ENR) == 4);
}

/* RM 9.4 */
TEST(outputs) {
    rig_start();
    rig_fast();
    CHECK(get(MODER(A)) == 0xabffffff && get(MODER(B)) == 0xfffffebf && get(MODER(C)) == 0xffffffff);
    CHECK(bench_drives(b, PIN_PB0) == NH_Z);
    set(MODER(B), 0xfffffebc | 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_LOW);
    set(BSRR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_HIGH);
    CHECK(get(IDR(B)) & 1);
    set(BSRR(B), 1 | 1 << 16); /* setting wins, RM 9.4.7 */
    CHECK(bench_drives(b, PIN_PB0) == NH_HIGH);
    set(BRR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_LOW);
    set(OTYPER(B), 1);
    set(ODR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_Z);
    set(PUPDR(B), 1);
    CHECK(bench_pulls(b, PIN_PB0) == NH_HIGH);
    CHECK(get(IDR(B)) & 1);
    bench_wire(b, PIN_PB0, NH_LOW);
    CHECK(!(get(IDR(B)) & 1));
    set(MODER(B), 0xffffffff); /* RM 9.3.12: analog reads 0 */
    bench_wire(b, PIN_PB0, NH_HIGH);
    CHECK(get(IDR(B)) == 0);
}

/* RM 9.4.8 */
/* RM 9.3.13: an oscillator that runs has its pins, whatever the port says. */
TEST(pins_of_the_crystal) {
    rig_start();
    set(RCC_AHB2ENR, 0x7f);
    set(MODER(F), (get(MODER(F)) & ~0xfu) | 0x4); /* PF1 puts out its bit */
    no_fault();
    set_bits(RCC_CR, BIT(16));
    expect_fault("PF1 belongs to an oscillator");
}

TEST(locked_pins) {
    rig_start();
    rig_fast();
    set(MODER(B), 0xfffffebd);
    set(LCKR(B), BIT(16) | 1);
    set(LCKR(B), 1);
    set(LCKR(B), BIT(16) | 1);
    CHECK(get(LCKR(B)) == (BIT(16) | 1));
    set(MODER(B), 0xfffffebc);
    expect_fault("PB0 is locked");
    CHECK(get(MODER(B)) == 0xfffffebd);
}

TEST(alternate_functions) {
    rig_start();
    rig_fast();
    set(AFR(B, 0), 15); /* EVENTOUT */
    set(MODER(B), 0xfffffebe);
    expect_fault("the alternate function 15 of PB0 is not modelled");
    set(AFR(B, 0), 1);
    run_for(200 * NH_US);
    expect_fault("PB0 has no alternate function 1");
    /* A program may be on its way to another function. */
    set(AFR(B, 0), 0);
    set(MODER(B), 0xffffffbe);
    run_for(20 * NH_US);
    set(AFR(B, 0), 2);
    run_for(NH_MS);
    no_fault();
    /* Function 0 of PB15 is there, but not modelled: RTC_REFIN. */
    set(MODER(B), 0xbfffffbe);
    run_for(20 * NH_US);
    set(AFR(B, 8), 5u << 28); /* SPI2_MOSI */
    run_for(NH_MS);
    no_fault();
    set(AFR(B, 8), 0);
    run_for(200 * NH_US);
    expect_fault("the alternate function 0 of PB15 is not modelled");
}

static void falling(int pin) {
    bench_wire(b, pin, NH_HIGH);
    run_for(NH_US);
    bench_wire(b, pin, NH_LOW);
    run_for(NH_US);
}

/* RM 15.3 */
TEST(interrupts_of_pins) {
    rig_start();
    rig_fast();
    set(MODER(B), 0xfffffeb0);
    set(SYSCFG_EXTICR(1), B << 4);
    set_bits(EXTI_IMR1, 2);
    set(EXTI_FTSR1, 2);
    enable(EXTI1);
    bench_wire(b, PIN_PB0, NH_LOW);
    falling(PIN_PB0);
    CHECK(entered() == NO_HANDLER);
    falling(PIN_PB1);
    CHECK(entered() == EXTI1);
    CHECK(get(EXTI_PR1) == 2);
    leave();
    CHECK(entered() == EXTI1); /* the flag still stands */
    set(EXTI_PR1, 2);
    leave();
    CHECK(entered() == NO_HANDLER);
    /* A rising edge as well */
    set(EXTI_RTSR1, 2);
    bench_wire(b, PIN_PB1, NH_HIGH);
    run_for(NH_US);
    CHECK(entered() == EXTI1);
    set(EXTI_PR1, 2);
    leave();
    /* By software */
    set(EXTI_SWIER1, 2);
    CHECK(entered() == EXTI1);
    set(EXTI_PR1, 2);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* Lines 5 to 9 share an interrupt. */
TEST(shared_interrupt) {
    rig_start();
    rig_fast();
    set(MODER(A), 0xabffffff & ~(3u << 10 | 3u << 14));
    set_bits(EXTI_IMR1, BIT(5) | BIT(7));
    set(EXTI_RTSR1, BIT(5) | BIT(7));
    enable(EXTI9_5);
    bench_wire(b, PIN_PA5, NH_HIGH);
    bench_wire(b, PIN_PA7, NH_HIGH);
    run_for(NH_US);
    CHECK(entered() == EXTI9_5);
    CHECK(get(EXTI_PR1) == (BIT(5) | BIT(7)));
    set(EXTI_PR1, BIT(5));
    leave();
    CHECK(entered() == EXTI9_5);
    set(EXTI_PR1, BIT(7));
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* A sleeping core goes on after an event and after an interrupt. */
TEST(waking_up) {
    rig_start();
    rig_fast();
    set(MODER(A), 0xabfffffc);
    set(EXTI_RTSR1, 1);
    set_bits(EXTI_EMR1, 1);
    play((nh_cpu_event)NH_CPU_WFE, 0);
    if (rig_runs()) /* the event of an earlier handler */
        play((nh_cpu_event)NH_CPU_WFE, 0);
    CHECK(!rig_runs());
    run_for(NH_MS);
    CHECK(!rig_runs());
    bench_wire(b, PIN_PA0, NH_HIGH);
    run_for(NH_US);
    CHECK(rig_runs() && entered() == NO_HANDLER);
    CHECK(get(EXTI_PR1) == 0);
    bench_wire(b, PIN_PA0, NH_LOW);
    set_bits(EXTI_IMR1, 1);
    enable(EXTI0);
    wfi();
    CHECK(!rig_runs());
    bench_wire(b, PIN_PA0, NH_HIGH);
    run_for(NH_US);
    CHECK(rig_runs() && entered() == EXTI0);
}

/* DS12589 table 12, note 6: until UCPD1_DBDIS is set, a high level at PA9 pulls PB6 down, and PA10 does so
 * with PB4. The pins as they are after a reset do not mind. */
TEST(dead_battery) {
    rig_start();
    rig_fast();
    set_bits(RCC_APB1ENR, BIT(28)); /* PWR */
    bench_wire(b, PIN_PA9, NH_HIGH);
    bench_wire(b, PIN_PA10, NH_HIGH);
    run_for(NH_US);
    no_fault();
    pin_mode(B, 6, 0);
    expect_fault("PB6 is pulled down with 5.1 kohm");
    pin_mode(B, 6, 3);
    pin_mode(B, 4, 1);
    expect_fault("PB4 is pulled down with 5.1 kohm");
    set(0x40007008, 1u << 14); /* PWR_CR3 */
    pin_mode(B, 6, 0);
    bench_wire(b, PIN_PA9, NH_LOW);
    run_for(NH_US);
    bench_wire(b, PIN_PA9, NH_HIGH);
    run_for(NH_US);
    no_fault();
}

/* The other order: the pin is in use when the level comes. */
TEST(dead_battery_later) {
    rig_start();
    rig_fast();
    pin_mode(B, 6, 0);
    no_fault();
    pin_mode(A, 9, 1);
    no_fault();
    set(BSRR(A), 1u << 9);
    run_for(NH_US);
    expect_fault("PB6 is pulled down with 5.1 kohm");
}

int main(void) {
    RUN(blocks_that_do_not_answer);
    RUN(memory);
    RUN(outputs);
    RUN(pins_of_the_crystal);
    RUN(locked_pins);
    RUN(alternate_functions);
    RUN(interrupts_of_pins);
    RUN(shared_interrupt);
    RUN(waking_up);
    RUN(dead_battery);
    RUN(dead_battery_later);
    return verdict();
}
