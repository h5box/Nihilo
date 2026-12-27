/* pins.c - what the buses answer, pads, and the lines of EXTI. RM chapters 2, 8, 9 and 12. */
#include "rig.h"

enum { EXTI0 = 6, EXTI1 = 7, EXTI9_5 = 23, EXTI15_10 = 40 };

/* RM 7.3, and what the model does not have */
TEST(blocks_that_do_not_answer) {
    rig_start();
    CHECK(get(ODR(B)) == 0);
    expect_fault("GPIOB is used while its clock is off");
    set(ODR(B), 1);
    expect_fault("GPIOB is used while its clock is off");
    set(RCC_AHB1ENR, 2);
    set(ODR(B), 1);
    CHECK(get(ODR(B)) == 1);
    set(RCC_AHB1RSTR, 2);
    get(ODR(B));
    expect_fault("held in reset");
    set(RCC_AHB1RSTR, 0);
    CHECK(get(ODR(B)) == 0);
    get(0x40012c00);
    expect_fault("SDIO is not modelled");
    get(0x40015000);
    CHECK(entered() == -13);
    expect_fault("nothing at the address 0x40015000");
    CHECK(get(0xe000ed38) == 0x40015000); /* BFAR */
}

TEST(memory) {
    rig_start();
    for (uint32_t at = 0; at < 0x20020000 - 0x20000000; at += 0x7fc)
        set(0x20000000 + at, 0xa5000000 + at);
    for (uint32_t at = 0; at < 0x20020000 - 0x20000000; at += 0x7fc)
        CHECK(get(0x20000000 + at) == 0xa5000000 + at);
    /* RM 2.3.1: CCM RAM, which has a clock of its own */
    for (uint32_t at = 0; at < 0x10000; at += 0x3fc)
        set(0x10000000 + at, 0x5a000000 + at);
    for (uint32_t at = 0; at < 0x10000; at += 0x3fc)
        CHECK(get(0x10000000 + at) == 0x5a000000 + at);
    CHECK(get(0x20000000) == 0xa5000000);
    set(0x10000004, 0x01020304);
    CHECK(get8(0x10000006) == 0x02 && get16(0x10000004) == 0x0304);
    CHECK(get(0x08000000) == get(0) && get(0) == 0x20020000);
    CHECK(get16(0x1fff7a22) == 1024); /* RM 39.2, KiB */
    /* DS tables 69, 70 and 73, 12 bits at 3.3 V */
    CHECK_NEAR(get16(0x1fff7a2a) * 3.3 / 4095, 1.21, 1e-3);
    CHECK_NEAR(get16(0x1fff7a2c) * 3.3 / 4095, 0.76 + 5 * 2.5e-3, 1e-3);
    CHECK_NEAR(get16(0x1fff7a2e) * 3.3 / 4095, 0.76 + 85 * 2.5e-3, 1e-3);
    /* RM 2.3.3: bit 5 of the byte at 0x20000300 */
    set(0x20000300, 0);
    set(0x22006014, 1);
    CHECK(get(0x20000300) == 0x20 && get(0x22006014) == 1);
    set(0x22006014, 0);
    CHECK(get(0x20000300) == 0);
    set(0x42000000 + 0x23830 * 32 + 4 * 2, 1); /* the clock of port C */
    CHECK(get(RCC_AHB1ENR) == (BIT(20) | 4));
    set(0x10000000, 7);
    clear_bits(RCC_AHB1ENR, BIT(20));
    get(0x10000000);
    expect_fault("nothing at the address 0x10000000");
}

/* RM 8.4 */
TEST(outputs) {
    rig_start();
    rig_fast();
    CHECK(get(MODER(A)) == 0xa8000000 && get(MODER(B)) == 0x280 && get(MODER(C)) == 0);
    CHECK(bench_drives(b, PIN_PB0) == NH_Z);
    set(MODER(B), 0x280 | 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_LOW);
    set(BSRR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_HIGH);
    CHECK(get(IDR(B)) & 1);
    set(BSRR(B), 1 | 1 << 16); /* setting wins, RM 8.4.7 */
    CHECK(bench_drives(b, PIN_PB0) == NH_HIGH);
    set(BSRR(B), 1 << 16);
    CHECK(bench_drives(b, PIN_PB0) == NH_LOW);
    set(OTYPER(B), 1);
    set(ODR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_Z);
    set(PUPDR(B), 1);
    CHECK(bench_pulls(b, PIN_PB0) == NH_HIGH);
    CHECK(get(IDR(B)) & 1);
    bench_wire(b, PIN_PB0, NH_LOW);
    CHECK(!(get(IDR(B)) & 1));
    set(MODER(B), 0xffffffff); /* RM 8.3.12: analog reads 0 */
    bench_wire(b, PIN_PB0, NH_HIGH);
    CHECK(get(IDR(B)) == 0);
}

/* RM 8.4.8 */
TEST(locked_pins) {
    rig_start();
    rig_fast();
    set(MODER(B), 0x281);
    set(LCKR(B), BIT(16) | 1);
    set(LCKR(B), 1);
    set(LCKR(B), BIT(16) | 1);
    CHECK(get(LCKR(B)) == (BIT(16) | 1));
    set(MODER(B), 0x280);
    expect_fault("PB0 is locked");
    CHECK(get(MODER(B)) == 0x281);
}

TEST(alternate_functions) {
    rig_start();
    rig_fast();
    set(AFR(B, 0), 15); /* EVENTOUT */
    set(MODER(B), 0x282);
    expect_fault("EVENTOUT, the alternate function 15 is not modelled");
    set(AFR(B, 0), 4);
    run_for(200 * NH_US);
    expect_fault("PB0 has no alternate function 4");
}

/* 8.4.1 and 8.4.9: two registers, and no word about which comes first. */
TEST(mode_before_function) {
    rig_start();
    rig_fast();
    set(MODER(B), 0x282); /* PB0 with the function 0, which it does not have */
    run_for(20 * NH_US);
    set(AFR(B, 0), 2); /* TIM3_CH3 */
    run_for(NH_MS);
    no_fault();
    /* Function 0 of PA8 is there, but not modelled: MCO1. */
    set(MODER(A), 0xa8020000);
    run_for(20 * NH_US);
    set(AFR(A, 8), 1); /* TIM1_CH1 */
    run_for(NH_MS);
    no_fault();
    set(AFR(A, 8), 0);
    run_for(200 * NH_US);
    expect_fault("the alternate function 0 of PA8 is not modelled");
}

static void falling(int pin) {
    bench_wire(b, pin, NH_HIGH);
    run_for(NH_US);
    bench_wire(b, pin, NH_LOW);
    run_for(NH_US);
}

/* RM 12.2 */
TEST(interrupts_of_pins) {
    rig_start();
    rig_fast();
    set(MODER(B), 0x280);
    set(SYSCFG_EXTICR(1), B << 4);
    set_bits(EXTI_IMR, 2);
    set(EXTI_FTSR, 2);
    enable(EXTI1);
    bench_wire(b, PIN_PB0, NH_LOW);
    falling(PIN_PB0);
    CHECK(entered() == NO_HANDLER);
    falling(PIN_PB1);
    CHECK(entered() == EXTI1);
    CHECK(get(EXTI_PR) == 2);
    leave();
    CHECK(entered() == EXTI1); /* the flag still stands */
    set(EXTI_PR, 2);
    leave();
    CHECK(entered() == NO_HANDLER);
    /* A rising edge as well */
    set(EXTI_RTSR, 2);
    bench_wire(b, PIN_PB1, NH_HIGH);
    run_for(NH_US);
    CHECK(entered() == EXTI1);
    set(EXTI_PR, 2);
    leave();
    /* By software */
    set(EXTI_SWIER, 2);
    CHECK(entered() == EXTI1);
    set(EXTI_PR, 2);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* Lines 5 to 9 share an interrupt. */
TEST(shared_interrupt) {
    rig_start();
    rig_fast();
    set_bits(EXTI_IMR, BIT(5) | BIT(7));
    set(EXTI_RTSR, BIT(5) | BIT(7));
    enable(EXTI9_5);
    bench_wire(b, PIN_PA5, NH_HIGH);
    bench_wire(b, PIN_PA7, NH_HIGH);
    run_for(NH_US);
    CHECK(entered() == EXTI9_5);
    CHECK(get(EXTI_PR) == (BIT(5) | BIT(7)));
    set(EXTI_PR, BIT(5));
    leave();
    CHECK(entered() == EXTI9_5);
    set(EXTI_PR, BIT(7));
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* A sleeping core goes on after an event and after an interrupt. */
TEST(waking_up) {
    rig_start();
    rig_fast();
    set(EXTI_RTSR, 1);
    set_bits(EXTI_EMR, 1);
    play((nh_cpu_event)NH_CPU_WFE, 0);
    if (rig_runs()) /* the event of an earlier handler */
        play((nh_cpu_event)NH_CPU_WFE, 0);
    CHECK(!rig_runs());
    run_for(NH_MS);
    CHECK(!rig_runs());
    bench_wire(b, PIN_PA0, NH_HIGH);
    run_for(NH_US);
    CHECK(rig_runs() && entered() == NO_HANDLER);
    /* Another word of the manual than for later chips: the bit shows the edge even without a mask. */
    CHECK(get(EXTI_PR) == 1);
    set(EXTI_PR, 1);
    bench_wire(b, PIN_PA0, NH_LOW);
    set_bits(EXTI_IMR, 1);
    enable(EXTI0);
    wfi();
    CHECK(!rig_runs());
    bench_wire(b, PIN_PA0, NH_HIGH);
    run_for(NH_US);
    CHECK(rig_runs() && entered() == EXTI0);
}

int main(void) {
    RUN(blocks_that_do_not_answer);
    RUN(memory);
    RUN(outputs);
    RUN(locked_pins);
    RUN(alternate_functions);
    RUN(mode_before_function);
    RUN(interrupts_of_pins);
    RUN(shared_interrupt);
    RUN(waking_up);
    return verdict();
}
