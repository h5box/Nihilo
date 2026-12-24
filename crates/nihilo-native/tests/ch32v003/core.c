/* core.c - interrupts, exceptions, SysTick and sleep. RM chapter 6, QK chapters 2, 3 and 5. */
#include "rig.h"

#include <stdio.h>

enum { MIE = 1 << 3, MPIE = 1 << 7, HWSTKEN = 1, INESTEN = 2 };
enum { SLEEPONEXIT = 1 << 1, WFITOWFE = 1 << 3, SEVONPEND = 1 << 4, SETEVENT = 1 << 5 };

static bool in(uint32_t set_of_two, int n) {
    return get(set_of_two + (n < 32 ? 0 : 4)) >> (n & 31) & 1;
}

/* ------------------------------------------------------------- interrupts */

TEST(an_interrupt) {
    rig_play(0);
    enable(V_EXTI);
    CHECK(in(PFIC_ISR1, V_EXTI) && in(PFIC_IENR1, V_EXTI) && !in(PFIC_IACTR1, V_EXTI));
    CHECK(entered() < 0);
    nh_time before = bench_now(b);
    pend(V_EXTI);
    CHECK(entered() == V_EXTI && csr(MEPC) == 0x100 && csr(MCAUSE) == (BIT(31) | V_EXTI));
    /* QK 2.2: MIE waits in MPIE while the handler runs. */
    CHECK((csr(MSTATUS) & (MIE | MPIE)) == MPIE);
    CHECK(in(PFIC_IACTR1, V_EXTI) && !in(PFIC_IPR1, V_EXTI) && (get(PFIC_GISR) & 0x3ff) == 0x101);
    CHECK_TIME(rig_resumes() - before, 14 * 125 * NH_NS, 1 * NH_NS);
    mret();
    CHECK(cpu()->pc == 0x100 && (csr(MSTATUS) & MIE) && !in(PFIC_IACTR1, V_EXTI) && get(PFIC_GISR) == 0);
}

TEST(what_holds_an_interrupt_back) {
    rig_play(0);
    pend(V_EXTI);
    CHECK(entered() < 0 && in(PFIC_IPR1, V_EXTI)); /* not enabled */
    set_csr(MSTATUS, 0);
    enable(V_EXTI);
    CHECK(entered() < 0);
    set(PFIC_IPRR1, BIT(V_EXTI));
    set_csr(MSTATUS, MIE);
    CHECK(entered() < 0 && !in(PFIC_IPR1, V_EXTI)); /* taken back */
    set_csr(MSTATUS, 0);
    pend(V_EXTI);
    set_csr(MSTATUS, MIE);
    CHECK(entered() == V_EXTI); /* as soon as MIE allows it */
    mret();
    set(PFIC_IRER1, BIT(V_EXTI));
    pend(V_EXTI);
    CHECK(entered() < 0 && !in(PFIC_ISR1, V_EXTI));
}

/* QK 3.1: bits 7 and 6 of the priority; with nesting, bit 7 decides who interrupts whom. */
TEST(priorities) {
    rig_play(INESTEN);
    enable(V_EXTI);
    enable(V_TIM2);
    enable(V_WWDG);
    set8(PFIC_IPRIOR + V_EXTI, 0xff);
    CHECK((get(PFIC_IPRIOR + V_EXTI) & 0xff) == 0xc0);
    set8(PFIC_IPRIOR + V_TIM2, 0x40);
    set8(PFIC_IPRIOR + V_WWDG, 0x00);
    set_csr(MSTATUS, 0);
    pend(V_EXTI);
    pend(V_TIM2);
    set_csr(MSTATUS, MIE);
    CHECK(entered() == V_TIM2); /* the more urgent of two, not the lower number */
    cpu()->pc = 0x200;
    pend(V_WWDG);
    CHECK(cpu()->pc == 0x200); /* bit 7 is the same, so it waits */
    mret();
    CHECK(entered() == V_WWDG && csr(MEPC) == 0x100);
    mret();
    CHECK(entered() == V_EXTI);
    cpu()->pc = 0x300;
    pend(V_WWDG);
    CHECK(entered() == V_WWDG && csr(MEPC) == 0x300); /* interrupts the handler */
    CHECK((get(PFIC_GISR) & 0x1ff) == 0x103);
    /* QK 2.2: no third level, so MIE is off now */
    CHECK(!(csr(MSTATUS) & MIE));
    mret();
    CHECK(cpu()->pc == 0x300 && csr(MCAUSE) == (BIT(31) | V_EXTI) && csr(MEPC) == 0x100);
    mret();
    CHECK(cpu()->pc == 0x100);
}

TEST(no_nesting_unless_enabled) {
    rig_play(0);
    enable(V_EXTI);
    enable(V_WWDG);
    set8(PFIC_IPRIOR + V_EXTI, 0xc0);
    pend(V_EXTI);
    cpu()->pc = 0x300;
    pend(V_WWDG);
    CHECK(cpu()->pc == 0x300);
    mret();
    CHECK(entered() == V_WWDG);
}

/* QK 3.5 */
TEST(vector_modes) {
    rig_play(0);
    enable(V_EXTI);
    set_csr(MTVEC, 0x400);
    pend(V_EXTI);
    CHECK(cpu()->pc == 0x400);
    mret();
    set_csr(MTVEC, 0x401);
    pend(V_EXTI);
    CHECK(cpu()->pc == 0x400 + 4 * V_EXTI);
    mret();
    /* QK 3.2: a vector table free interrupt has its address in a register. */
    set(PFIC_VTFIDR, V_EXTI);
    set(PFIC_VTFADDRR0, 0x2001);
    pend(V_EXTI);
    CHECK(cpu()->pc == 0x2000);
    mret();
    set(PFIC_VTFADDRR0, 0x2000);
    pend(V_EXTI);
    CHECK(cpu()->pc == 0x400 + 4 * V_EXTI);
    mret();
    /* WCH's library writes the numbers byte by byte. */
    set8(PFIC_VTFIDR + 1, V_TIM2);
    CHECK(get(PFIC_VTFIDR) == (V_TIM2 << 8 | V_EXTI) && get8(PFIC_VTFIDR + 1) == V_TIM2);
    set(PFIC_VTFADDRR1, 0x2101);
    enable(V_TIM2);
    pend(V_TIM2);
    CHECK(cpu()->pc == 0x2100);
    mret();
    set8(PFIC_IENR1, 1);
    fault("only IPRIOR and VTFIDR take accesses of 1 byte");
    set_csr(MTVEC, 0x500);
    fault("not aligned");
}

/* QK table 3-3 */
TEST(hardware_stacking) {
    static const int saved[] = {1, 5, 6, 7, 10, 11, 12, 13, 14, 15};
    rig_play(HWSTKEN | INESTEN);
    enable(V_EXTI);
    enable(V_WWDG);
    set8(PFIC_IPRIOR + V_EXTI, 0xc0);
    for (int i = 1; i < 16; i++)
        cpu()->x[i] = i == 2 ? 0x20000800 : 0x1000u + (uint32_t)i;
    nh_time before = bench_now(b);
    pend(V_EXTI);
    CHECK_TIME(rig_resumes() - before, 16 * 125 * NH_NS, 1 * NH_NS);
    CHECK(cpu()->x[2] == 0x20000800 - 48);
    for (int i = 0; i < 10; i++)
        CHECK(word_at(0x20000800 - 4 * (uint32_t)(i + 1)) == 0x1000u + (uint32_t)saved[i]);
    for (int i = 0; i < 10; i++)
        cpu()->x[saved[i]] = 0x2000u + (uint32_t)i;
    pend(V_WWDG);
    CHECK(entered() == V_WWDG && cpu()->x[2] == 0x20000800 - 96);
    for (int i = 0; i < 10; i++)
        cpu()->x[saved[i]] = 0;
    mret();
    for (int i = 0; i < 10; i++)
        CHECK(cpu()->x[saved[i]] == 0x2000u + (uint32_t)i);
    mret();
    CHECK(cpu()->x[2] == 0x20000800 && cpu()->x[1] == 0x1001 && cpu()->x[15] == 0x100f);
}

/* A peripheral keeps asking until its flag is cleared. */
TEST(a_request_that_stays) {
    rig_play(0);
    enable(V_SYSTICK);
    set(STK_CMPLR, 100);
    set(STK_CTLR, 7);
    run_for(20 * NH_US);
    CHECK(entered() == V_SYSTICK);
    mret();
    CHECK(entered() == V_SYSTICK);
    set(STK_SR, 0);
    mret();
    CHECK(entered() < 0);
}

TEST(numbers_of_the_core) {
    rig_play(0);
    /* QK chapter 7 and RM 18.2 */
    CHECK(csr(0xf12) == 0xdc68d841 && csr(0xf13) == 0xdc688001 && csr(0x301) == 0x40800014);
    set_csr(0xf12, 1);
    fault("CSR 0xf12 is read-only");
    set_csr(0xf13, 1);
    fault("CSR 0xf13 is read-only");
    set_csr(0x301, 1);
    fault("CSR 0x301 is read-only");
    set_csr(MSTATUS, 0x1880);
    set_csr(MSTATUS, 0x21880); /* MPRV of larger cores */
    fault("CSR 0x300 has no bits 0x00020000 on this core");
    set_csr(MSTATUS, 0x1884);
    fault("CSR 0x300 has no bits 0x00000004 on this core");
    CHECK((csr(MSTATUS) & (3 << 11)) == 3 << 11);
    csr(0x345);
    fault("CSR 0x345 is not documented");
    set_csr(INTSYSCR, 4);
    fault("EABIEN in INTSYSCR is not modelled");
}

/* ------------------------------------------------------------- exceptions */

TEST(exceptions) {
    static const struct {
        nh_cpu_event event;
        uint32_t cause;
        const char *text;
    } list[] = {
        {NH_CPU_ECALL, 11, NULL},
        {NH_CPU_EBREAK, 3, NULL},
        {NH_CPU_ILLEGAL, 2, "illegal instruction"},
        {NH_CPU_LOAD_MISALIGNED, 4, "is not aligned"},
        {NH_CPU_STORE_MISALIGNED, 6, "is not aligned"},
        {NH_CPU_BAD_FETCH, 1, "there is no code"},
    };
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        rig_play(0);
        play(list[i].event, 0x1234);
        CHECK(entered() == 3 && csr(MCAUSE) == list[i].cause && csr(MEPC) == 0x100);
        if (list[i].text)
            fault(list[i].text);
        rig_end();
    }
    /* One inside its own handler leaves nothing to go on with. */
    rig_play(0);
    play(NH_CPU_ECALL, 0);
    play(NH_CPU_ECALL, 0);
    fault("the core locks up");
    CHECK(cpu()->asleep);
    pend(V_EXTI);
    enable(V_EXTI);
    run_for(NH_S);
    CHECK(cpu()->asleep);
}

/* ---------------------------------------------------------------- SysTick */

/* RM 6.5.4. HCLK is 8 MHz after a reset. */
TEST(systick_counts) {
    rig_play(0);
    set(STK_CTLR, 1); /* HCLK/8 */
    run_for(100 * NH_US);
    CHECK(get(STK_CNTL) == 100);
    set(STK_CTLR, 5); /* HCLK */
    set(STK_CNTL, 0);
    run_for(100 * NH_US);
    CHECK(get(STK_CNTL) == 800);
    set(STK_CTLR, 4);
    run_for(100 * NH_US);
    CHECK(get(STK_CNTL) == 800);
    set(STK_CNTL, 0xfffffff0);
    set(STK_CTLR, 5);
    run_for(4 * NH_US);
    CHECK(get(STK_CNTL) == 16); /* 32 bits, then from 0 */
}

TEST(systick_compares) {
    rig_play(0);
    enable(V_SYSTICK);
    set(STK_CMPLR, 799);
    set(STK_CTLR, 0xd); /* STRE, STCLK, STE, no interrupt */
    run_for(99 * NH_US);
    CHECK(get(STK_SR) == 0);
    run_for(1 * NH_US);
    CHECK(get(STK_SR) == 1 && get(STK_CNTL) == 0 && entered() < 0);
    set(STK_SR, 0);
    set(STK_CTLR, 0xf);
    /* With STRE it comes every CMP + 1 counts. */
    for (int i = 1; i <= 3; i++) {
        nh_time at = 13500 * NH_US + (nh_time)(100 + 100 * i) * NH_US;
        run_to(at - 500 * NH_NS);
        CHECK(entered() < 0);
        run_to(at);
        CHECK(entered() == V_SYSTICK);
        set(STK_SR, 0);
        mret();
    }
    set(STK_CTLR, 7);
    set(STK_SR, 0);
    set(STK_CNTL, 0);
    run_for(150 * NH_US);
    CHECK(entered() == V_SYSTICK && get(STK_CNTL) == 1200); /* counts on */
}

/* The model does not count, it calculates. Here somebody counts. */
TEST(systick_against_counting) {
    uint32_t seed = 1;
    for (int round = 0; round < 60; round++) {
        rig_play(0);
        uint32_t cmp = random_below(&seed, 40), cnt = random_below(&seed, 60), reload = round & 1;
        bool flag = false;
        set(STK_CMPLR, cmp);
        set(STK_CNTL, cnt);
        set(STK_CTLR, 5 | reload << 3);
        for (int step = 0; step < 40; step++) {
            uint32_t n = random_below(&seed, 50);
            for (uint32_t i = 0; i < n; i++) {
                cnt = reload && cnt == cmp ? 0 : cnt + 1;
                flag |= cnt == cmp;
            }
            run_for(n * 125 * NH_NS);
            CHECK(get(STK_CNTL) == cnt && get(STK_SR) == flag);
            if (random_below(&seed, 4) == 0) {
                set(STK_SR, 0);
                flag = false;
            }
        }
        rig_end();
    }
}

TEST(software_interrupt) {
    rig_play(0);
    enable(V_SOFTWARE);
    set(STK_CTLR, BIT(31));
    CHECK(entered() == V_SOFTWARE);
    set(STK_CTLR, 0);
    mret();
    CHECK(entered() < 0);
}

/* ------------------------------------------------------------------ sleep */

static void alarm_after(int us) {
    set(STK_CTLR, 0);
    set(STK_SR, 0);
    set(STK_CNTL, 0);
    set(STK_CMPLR, 8 * (uint32_t)us);
    set(STK_CTLR, 7);
}

TEST(sleep_until_an_interrupt) {
    rig_play(0);
    enable(V_SYSTICK);
    alarm_after(1000);
    nh_time before = bench_now(b);
    wfi();
    CHECK(cpu()->asleep);
    run_for(2 * NH_MS);
    CHECK(!cpu()->asleep && entered() == V_SYSTICK);
    /* DS table 3-13: 30 us to wake up; then the entry. */
    CHECK_TIME(rig_resumes() - before, NH_MS + 30 * NH_US + 14 * 125 * NH_NS, 200 * NH_NS);
    set(STK_SR, 0);
    mret();
    /* Nothing to wait for if an interrupt is there already. */
    set_csr(MSTATUS, 0);
    pend(V_SYSTICK);
    wfi();
    CHECK(cpu()->asleep);
    fault("only a reset can end this sleep");
}

/* The manuals do not say it, but WCH's __WFE() runs in RAM and waits there after it. */
TEST(sleep_in_the_flash) {
    rig_play(0);
    enable(V_SYSTICK);
    cpu()->pc = 0x100;
    play(NH_CPU_WFI, 0);
    fault("sleeps at 0x00fc in the flash");
}

/* QK 5.1 and 5.2: WFITOWFE waits for an event, and no handler has to run. */
TEST(sleep_until_an_event) {
    rig_play(0);
    set_csr(MSTATUS, 0);
    set(PFIC_SCTLR, SEVONPEND);
    /* An event that came before is not lost: the first WFE goes on at once. */
    set(PFIC_SCTLR, SEVONPEND | WFITOWFE | SETEVENT);
    wfi();
    CHECK(!cpu()->asleep);
    set(PFIC_SCTLR, SEVONPEND | WFITOWFE);
    alarm_after(500);
    nh_time before = bench_now(b);
    wfi();
    CHECK(cpu()->asleep);
    run_for(NH_MS);
    CHECK(!cpu()->asleep && cpu()->pc == 0x20000100);
    CHECK_TIME(rig_resumes() - before, 530 * NH_US, 200 * NH_NS);
    /* The bit is gone after one use, so this is a WFI again. */
    CHECK(!(get(PFIC_SCTLR) & WFITOWFE));
    /* "Only enabled events and enabled interrupts", and none can be taken now. */
    set(PFIC_SCTLR, WFITOWFE);
    wfi();
    fault("without SEVONPEND");
}

TEST(sleep_on_exit) {
    rig_play(0);
    enable(V_SYSTICK);
    set(PFIC_SCTLR, SLEEPONEXIT);
    alarm_after(100);
    run_for(200 * NH_US);
    CHECK(entered() == V_SYSTICK && !cpu()->asleep);
    alarm_after(100);
    mret();
    CHECK(cpu()->asleep);
    run_for(200 * NH_US);
    CHECK(entered() == V_SYSTICK && !cpu()->asleep);
}

/* ------------------------------------------------------- resets by software */

static void reset_with(uint32_t reg, uint32_t value) {
    rig_play(0);
    set(RCC_RSTSCKR, BIT(24));
    CHECK(get(RCC_RSTSCKR) == 0);
    set(RCC_APB2PCENR, ON_PORT_D);
    set(PORT_D + CFGLR, 0x44434444);
    set(PORT_D + BSHR, BIT(4));
    CHECK(bench_drives(b, PIN_PD4) == NH_HIGH);
    set(0x20000100, 0x12345678);
    enable(V_EXTI);
    set(reg, value);
    CHECK(cpu()->asleep && bench_drives(b, PIN_PD4) == NH_Z);
    run_for(NH_MS);
    CHECK(!cpu()->asleep && cpu()->pc == 0);
    /* RM 3.2 and 3.4.9: everything is new but the RAM and the cause */
    CHECK(get(RCC_RSTSCKR) == BIT(28) && get(RCC_APB2PCENR) == 0 && !in(PFIC_ISR1, V_EXTI));
    CHECK(get(0x20000100) == 0x12345678 && csr(MSTATUS) == 3 << 11);
}

TEST(resets_by_software) {
    reset_with(PFIC_SCTLR, BIT(31));
    rig_end();
    reset_with(PFIC_CFGR, 0xbeef0080);
    rig_end();
    rig_play(0);
    set(PFIC_CFGR, 0x12340080);
    fault("PFIC_CFGR only takes 0xbeef0080");
}

int main(void) {
    RUN(an_interrupt);
    RUN(what_holds_an_interrupt_back);
    RUN(priorities);
    RUN(no_nesting_unless_enabled);
    RUN(vector_modes);
    RUN(hardware_stacking);
    RUN(a_request_that_stays);
    RUN(numbers_of_the_core);
    RUN(exceptions);
    RUN(systick_counts);
    RUN(systick_compares);
    RUN(systick_against_counting);
    RUN(software_interrupt);
    RUN(sleep_until_an_interrupt);
    RUN(sleep_in_the_flash);
    RUN(sleep_until_an_event);
    RUN(sleep_on_exit);
    RUN(resets_by_software);
    puts("ok");
}
