/* core.c - nh_cortex.c against the Armv7-M, Armv6-M and Armv8-M manuals (DDI 0403E, DDI 0419E, DDI 0553). */
#include <stdio.h>

#include "rig.h"

#define ISER 0xe000e100u
#define ICER 0xe000e180u
#define ISPR 0xe000e200u
#define ICPR 0xe000e280u
#define IABR 0xe000e300u
#define IPR 0xe000e400u
#define STCSR 0xe000e010u
#define STRVR 0xe000e014u
#define STCVR 0xe000e018u
#define ICSR 0xe000ed04u
#define VTOR 0xe000ed08u
#define AIRCR 0xe000ed0cu
#define SCR 0xe000ed10u
#define CCR 0xe000ed14u
#define SHPR 0xe000ed18u
#define SHCSR 0xe000ed24u
#define CFSR 0xe000ed28u
#define HFSR 0xe000ed2cu
#define BFAR 0xe000ed38u
#define CPACR 0xe000ed88u
#define FPCCR 0xe000ef34u
#define FPCAR 0xe000ef38u
#define DEMCR 0xe000edfcu
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u

#define IRQ(n) (16 + (n))
#define FLAG(name) it.core.cpu.flags[NH_FLAG_##name]
#define FPSCR it.core.cpu.flags[NH_FPSCR]
static const nh_cortex_kind all[] = {NH_CORTEX_M0PLUS, NH_CORTEX_M3, NH_CORTEX_M4F};

static void resets_as_told(void) {
    for (int i = 0; i < 3; i++) {
        start(all[i]);
        EQUAL(X[13], STACK);
        EQUAL(X[14], 0xffffffff);
        EQUAL(PC, CODE);
        EQUAL(get(CCR), all[i] == NH_CORTEX_M0PLUS ? 0x208 : all[i] == NH_CORTEX_M3 ? 0 : 0x200);
        EQUAL(get(AIRCR), 0xfa050000);
        EQUAL(get(STCSR), 0);
        set(AIRCR, 0x05fa0004);
        EQUAL(resets, 1);
        EQUAL(faults(), 0);
        set(AIRCR, 4);
        EQUAL(resets, 1);
        CHECK(said("key"));
    }
}

/* B1.5.6 and B1.5.8 */
static void takes_an_interrupt(void) {
    for (int i = 0; i < 3; i++) {
        start(all[i]);
        if (all[i] == NH_CORTEX_M3)
            set(CCR, 0x200);
        for (uint32_t r = 0; r < 13; r++)
            X[r] = 0x100 + r;
        X[14] = 0x08000123;
        X[13] = STACK - 12; /* not a multiple of 8 */
        PC = CODE + 0x20;
        FLAG(N) = FLAG(C) = it.core.cpu.flags[NH_MONITOR] = 1;
        work(100);
        line(3, true);
        EQUAL(PC, CODE + 0x20); /* not enabled */
        EQUAL(get(ISPR), 8);
        set(ISER, 8);
        EQUAL(PC, HANDLER(IRQ(3)));
        EQUAL(begins(), 100 + (i ? 12 : 15));
        EQUAL(it.core.ipsr, IRQ(3));
        EQUAL(X[14], 0xfffffff9);
        uint32_t at = STACK - 48;
        EQUAL(X[13], at);
        EQUAL(ram(at), 0x100);
        EQUAL(ram(at + 12), 0x103);
        EQUAL(ram(at + 16), 0x10c);
        EQUAL(ram(at + 20), 0x08000123);
        EQUAL(ram(at + 24), CODE + 0x20);
        EQUAL(ram(at + 28), 0xa1000200);
        EQUAL(get(ISPR), 0);
        EQUAL(get(ICSR), IRQ(3) | 1 << 11);
        work(20);
        line(3, false);
        EQUAL(it.core.cpu.flags[NH_MONITOR], 0);
        X[0] = X[12] = FLAG(N) = FLAG(C) = 0;
        FLAG(V) = it.core.cpu.flags[NH_MONITOR] = 1;
        bx_lr();
        EQUAL(PC, CODE + 0x20);
        EQUAL(X[13], STACK - 12);
        EQUAL(X[0], 0x100);
        EQUAL(X[12], 0x10c);
        EQUAL(X[14], 0x08000123);
        EQUAL(FLAG(N) << 3 | FLAG(Z) << 2 | FLAG(C) << 1 | FLAG(V), 10);
        EQUAL(it.core.cpu.flags[NH_MONITOR], 0);
        EQUAL(it.core.ipsr, 0);
        /* A line that is still high comes again. */
        work(20);
        line(3, true);
        work(20);
        bx_lr();
        EQUAL(PC, HANDLER(IRQ(3)));
        EQUAL(X[13], at);
        EQUAL(faults(), 0);
    }
}

/* B1.5.6: EPSR.IT travels in bits 26, 25 and 15 to 10 of the frame. */
static void leaves_an_it_block(void) {
    start(NH_CORTEX_M4F);
    set(ISER, 8);
    PC = CODE + 0x20;
    it.core.cpu.within = 0xa7;
    line(3, true);
    EQUAL(it.core.ipsr, IRQ(3));
    EQUAL(it.core.cpu.within, 0);
    EQUAL(ram(X[13] + 28) & 0x0600fc00, 0x0600a400);
    work(20);
    line(3, false);
    bx_lr();
    EQUAL(PC, CODE + 0x20);
    EQUAL(it.core.cpu.within, 0xa7);
    start(NH_CORTEX_M4F);
    EQUAL(it.core.cpu.within, 0);
    EQUAL(faults(), 0);
}

static void nests_by_priority(void) {
    start(NH_CORTEX_M4F);
    set(ISER, 0xff);
    set8(IPR + 1, 0x80);
    set8(IPR + 2, 0x40);
    set8(IPR + 3, 0x4f); /* only four bits exist */
    EQUAL(get(IPR), 0x40408000);
    line(1, true);
    EQUAL(it.core.ipsr, IRQ(1));
    work(50);
    line(2, true);
    EQUAL(it.core.ipsr, IRQ(2));
    EQUAL(X[14], 0xfffffff1);
    work(50);
    line(3, true); /* the same priority waits */
    EQUAL(it.core.ipsr, IRQ(2));
    EQUAL(get(IABR), 6);
    EQUAL(get(ICSR), IRQ(2) | (uint32_t)IRQ(3) << 12 | 1 << 22);
    line(2, false);
    uint32_t sp = X[13];
    uint64_t left = cycle();
    bx_lr(); /* B1.5.12: no registers in between */
    EQUAL(it.core.ipsr, IRQ(3));
    EQUAL(X[13], sp);
    EQUAL(begins(), left + 6);
    work(50);
    line(3, false);
    bx_lr();
    EQUAL(it.core.ipsr, IRQ(1));
    EQUAL(PC, HANDLER(IRQ(1)));
    line(1, false);
    bx_lr();
    EQUAL(it.core.ipsr, 0);
    EQUAL(X[13], STACK);

    /* B1.5.4: with PRIGROUP 6 only bit 7 decides, and the rest who comes first */
    set(AIRCR, 0x05fa0600);
    EQUAL(get(AIRCR), 0xfa050600);
    set8(IPR + 4, 0x70);
    set8(IPR + 5, 0x10);
    work(50);
    line(4, true);
    work(50);
    line(5, true);
    EQUAL(it.core.ipsr, IRQ(4));
    line(2, true);
    line(4, false);
    bx_lr();
    EQUAL(it.core.ipsr, IRQ(5));
    EQUAL(faults(), 0);
}

static void arrives_late(void) {
    start(NH_CORTEX_M4F);
    set(ISER, 6);
    set8(IPR + 1, 0x80);
    work(100);
    line(1, true);
    EQUAL(it.core.ipsr, IRQ(1));
    uint32_t sp = X[13];
    work(5);
    line(2, true);
    EQUAL(it.core.ipsr, IRQ(2));
    EQUAL(X[13], sp);
    EQUAL(X[14], 0xfffffff9);
    CHECK(begins() >= 112 && begins() < 125);
    work(50);
    line(2, false);
    bx_lr();
    EQUAL(it.core.ipsr, IRQ(1));
    line(1, false);
    bx_lr();
    EQUAL(X[13], STACK);
    EQUAL(it.core.ipsr, 0);
}

static void masks(void) {
    start(NH_CORTEX_M4F);
    set(ISER, 6);
    set8(IPR + 1, 0x50);
    set8(IPR + 2, 0x30);
    csr(NH_CORTEX_PRIMASK, NH_CSR_SET, 1);
    line(1, true);
    EQUAL(it.core.ipsr, 0);
    csr(NH_CORTEX_BASEPRI, NH_CSR_WRITE, 0x5f);
    EQUAL(csr(NH_CORTEX_PRIMASK, NH_CSR_CLEAR, 1), 1);
    EQUAL(it.core.ipsr, 0);
    EQUAL(csr(NH_CORTEX_BASEPRI_MAX, NH_CSR_WRITE, 0x60), 0x50);
    EQUAL(csr(NH_CORTEX_BASEPRI_MAX, NH_CSR_WRITE, 0x40), 0x50);
    EQUAL(csr(NH_CORTEX_BASEPRI_MAX, NH_CSR_WRITE, 0), 0x40);
    line(2, true);
    EQUAL(it.core.ipsr, IRQ(2));
    line(2, false);
    bx_lr();
    csr(NH_CORTEX_FAULTMASK, NH_CSR_SET, 1);
    csr(NH_CORTEX_BASEPRI, NH_CSR_WRITE, 0);
    EQUAL(it.core.ipsr, 0);
    csr(NH_CORTEX_FAULTMASK, NH_CSR_CLEAR, 1);
    EQUAL(it.core.ipsr, IRQ(1));
    EQUAL(faults(), 0);

    /* A HardFault cannot set it: nothing comes before that but an NMI. */
    event(NH_CPU_ILLEGAL, 0);
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    csr(NH_CORTEX_FAULTMASK, NH_CSR_SET, 1);
    EQUAL(it.core.faultmask, 0);
}

/* The way every RTOS begins its first task, and goes from one to the next. */
static void has_two_stacks(void) {
    for (int i = 0; i < 3; i++) {
        start(all[i]);
        X[0] = RAM + 0x1000;
        core(NH_CORTEX_MSR, 9, 0);
        X[0] = 2;
        core(NH_CORTEX_MSR, 20, 0);
        EQUAL(X[13], RAM + 0x1000);
        core(NH_CORTEX_MRS, 8, 1);
        EQUAL(X[1], STACK);
        PC = CODE;
        event(NH_CPU_ECALL, 7);
        EQUAL(it.core.ipsr, NH_CORTEX_SVCALL);
        EQUAL(PC, HANDLER(NH_CORTEX_SVCALL));
        EQUAL(X[14], 0xfffffffd);
        EQUAL(X[13], STACK);
        core(NH_CORTEX_MRS, 9, 1);
        EQUAL(X[1], RAM + 0xfe0);
        EQUAL(ram(X[1] + 24), CODE + 2);
        core(NH_CORTEX_MRS, 20, 1);
        EQUAL(X[1], 0);
        core(NH_CORTEX_MRS, 5, 1);
        EQUAL(X[1], NH_CORTEX_SVCALL);
        set(ICSR, 1 << 28); /* PendSV at the same priority waits */
        EQUAL(it.core.ipsr, NH_CORTEX_SVCALL);
        bx_lr();
        EQUAL(it.core.ipsr, NH_CORTEX_PENDSV);
        bx_lr();
        EQUAL(X[13], RAM + 0x1000);
        core(NH_CORTEX_MRS, 20, 1);
        EQUAL(X[1], 2);
        EQUAL(faults(), 0);
    }
}

/* B1.5.7 */
static void saves_floats(void) {
    start(NH_CORTEX_M4F);
    PC = CODE;
    event(NH_CPU_FLOAT, 0);
    CHECK(said("while the unit is off"));
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    EQUAL(get(CFSR), 1 << 19);
    EQUAL(get(HFSR), 1u << 30);

    start(NH_CORTEX_M4F);
    set(CPACR, 0xf << 20);
    EQUAL(it.core.cpu.no_float, 1);
    event(NH_CPU_FLOAT, 0);
    EQUAL(it.core.cpu.no_float, 0);
    EQUAL(it.core.control, 4);
    for (uint32_t i = 0; i < 32; i++)
        it.core.cpu.s[i] = 0x3f800000 + i;
    FPSCR = 0x80000000;
    set(ISER, 2);
    uint32_t at = STACK - 0x68;
    /* Its handler does not calculate: nothing is written. */
    work(100);
    line(1, true);
    EQUAL(begins(), 112);
    EQUAL(X[13], at);
    EQUAL(X[14], 0xffffffe9);
    EQUAL(ram(at + 0x20), 0);
    EQUAL(get(FPCAR), at + 0x20);
    EQUAL(get(FPCCR), 0xc0000001);
    EQUAL(it.core.cpu.no_float, 1);
    line(1, false);
    bx_lr();
    EQUAL(X[13], STACK);
    EQUAL(it.core.cpu.no_float, 0);
    EQUAL(get(FPCCR), 0xc0000000);
    /* It does. */
    work(100);
    line(1, true);
    event(NH_CPU_FLOAT, 0);
    EQUAL(ram(at + 0x20), 0x3f800000);
    EQUAL(ram(at + 0x5c), 0x3f80000f);
    EQUAL(ram(at + 0x60), 0x80000000);
    EQUAL(FPSCR, 0);
    it.core.cpu.s[0] = it.core.cpu.s[15] = 1;
    line(1, false);
    bx_lr();
    EQUAL(it.core.cpu.s[0], 0x3f800000);
    EQUAL(it.core.cpu.s[15], 0x3f80000f);
    EQUAL(FPSCR, 0x80000000);
    /* At once: 29 cycles */
    set(FPCCR, 1u << 31);
    work(100);
    uint64_t from = cycle();
    line(1, true);
    EQUAL(begins(), from + 29);
    EQUAL(ram(at + 0x20), 0x3f800000);
    EQUAL(faults(), 0);
}

static void ticks(void) {
    for (int i = 0; i < 3; i++) {
        start(all[i]);
        work(1000);
        set(STRVR, 99);
        set(STCVR, 5);
        set(STCSR, 7);
        work(1);
        EQUAL(get(STCVR), 99);
        work(98);
        EQUAL(get(STCVR), 1);
        EQUAL(it.core.ipsr, 0);
        work(1);
        EQUAL(get(STCVR), 0);
        EQUAL(it.core.ipsr, NH_CORTEX_SYSTICK);
        EQUAL(begins(), 1100 + (i ? 12 : 15));
        EQUAL(get(STCSR), 0x10007);
        EQUAL(get(STCSR), 7);
        bx_lr();
        work(99);
        EQUAL(it.core.ipsr, 0);
        work(1);
        EQUAL(it.core.ipsr, NH_CORTEX_SYSTICK);
        bx_lr();
        /* without interrupts, divided by 8 */
        set(STCSR, 0);
        set(STCVR, 0);
        set(STCSR, 1);
        work(8 * 99);
        EQUAL(get(STCVR), 1);
        EQUAL(get(STCSR), 1);
        work(8 * 250);
        EQUAL(get(STCSR), 0x10001);
        EQUAL(get(STCVR), 51);
        set(STCSR, 0);
        work(100);
        EQUAL(get(STCVR), 51);
        /* RVR 0 stops it at the next 0 */
        set(STRVR, 0);
        set(STCSR, 5);
        work(51);
        EQUAL(get(STCSR), 0x10005);
        work(1000);
        EQUAL(get(STCSR), 5);
        EQUAL(get(STCVR), 0);
        EQUAL(faults(), 0);
    }
}

static void counts_cycles(void) {
    start(NH_CORTEX_M4F);
    get(DWT_CYCCNT);
    CHECK(said("TRCENA"));
    set(DEMCR, 1 << 24);
    set(DWT_CTRL, 1);
    set(DWT_CYCCNT, 0);
    work(123);
    EQUAL(get(DWT_CYCCNT), 123);
    set(DWT_CTRL, 0);
    work(10);
    EQUAL(get(DWT_CYCCNT), 123);
    start(NH_CORTEX_M0PLUS);
    get(DWT_CYCCNT);
    CHECK(said("not modelled or does not exist"));
}

/* From one handler into the next: 6 cycles on the M4 (its TRM, 3.9.1), 8 on a real M0+ (from_first_to_second in
 * examples/truth/records/rp2040-exact-silicon-b2.txt). */
static void follows_at_once(void) {
    for (int i = 0; i < 3; i++) {
        start(all[i]);
        set(ISER, 6);
        line(1, true);
        EQUAL(it.core.ipsr, IRQ(1));
        line(2, true);
        line(1, false);
        work(100);
        bx_lr();
        EQUAL(it.core.ipsr, IRQ(2));
        EQUAL(begins() - cycle(), i ? 6 : 8);
    }
}

/* B1.5.17 to B1.5.19 */
static void sleeps_and_wakes(void) {
    for (int i = 0; i < 3; i++) {
        start(all[i]);
        set(ISER, 2);
        event(NH_CPU_WFI, 0);
        EQUAL(it.core.cpu.asleep, 1);
        work(500);
        line(2, true); /* not enabled */
        EQUAL(it.core.cpu.asleep, 1);
        line(1, true);
        EQUAL(it.core.cpu.asleep, 0);
        EQUAL(it.core.ipsr, IRQ(1));
        line(1, false);
        bx_lr();
        /* PRIMASK does not keep it asleep, but nothing is taken. */
        csr(NH_CORTEX_PRIMASK, NH_CSR_SET, 1);
        set(SCR, 4);
        event(NH_CPU_WFI, 0);
        EQUAL(deep_sleeps, 1);
        work(10);
        line(1, true);
        EQUAL(it.core.cpu.asleep, 0);
        EQUAL(it.core.ipsr, 0);
        event(NH_CPU_WFI, 0); /* it still waits */
        EQUAL(it.core.cpu.asleep, 0);
        line(1, false);
        set(ICPR, 2);
        csr(NH_CORTEX_PRIMASK, NH_CSR_CLEAR, 1);
        EQUAL(it.core.ipsr, 0);
        /* the event register */
        core(NH_CORTEX_SEV, 0, 0);
        event(NH_CPU_WFE, 0);
        EQUAL(it.core.cpu.asleep, 0);
        event(NH_CPU_WFE, 0);
        EQUAL(it.core.cpu.asleep, 1);
        line(2, false);
        set(ICPR, 4);
        set(SCR, 0x10); /* SEVONPEND */
        line(2, true);
        EQUAL(it.core.cpu.asleep, 0);
        EQUAL(it.core.ipsr, 0);
        /* SLEEPONEXIT */
        set(SCR, 2);
        line(1, true);
        line(1, false);
        bx_lr();
        EQUAL(it.core.ipsr, 0);
        EQUAL(it.core.cpu.asleep, 1);
        EQUAL(faults(), 0);
    }
}

static void tells_faults(void) {
    start(NH_CORTEX_M4F);
    PC = CODE + 4;
    event(NH_CPU_ILLEGAL, 0xde00);
    CHECK(said("illegal instruction 0xde00 at 0x08000404"));
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    EQUAL(ram(X[13] + 24), CODE + 4);
    EQUAL(get(CFSR), 1 << 16);
    EQUAL(get(HFSR), 1u << 30);
    set(CFSR, 1 << 16);
    EQUAL(get(CFSR), 0);
    /* and again inside */
    event(NH_CPU_ILLEGAL, 0xde00);
    CHECK(said("locks up"));
    EQUAL(it.core.cpu.asleep, 1);
    line(1, true);
    set(ISER, 2);
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);

    start(NH_CORTEX_M4F);
    set(SHCSR, 7 << 16);
    set(CCR, 0x218);
    EQUAL(get(CCR), 0x218);
    EQUAL(it.core.cpu.traps, NH_TRAP_DIVISION | NH_TRAP_UNALIGNED);
    set(CCR, 0x200);
    EQUAL(it.core.cpu.traps, 0);
    bx(HANDLER(3));
    CHECK(said("without bit 0"));
    EQUAL(it.core.ipsr, NH_CORTEX_USAGEFAULT);
    EQUAL(ram(X[13] + 24), HANDLER(3));
    EQUAL(get(CFSR), 1 << 17);
    EQUAL(get(HFSR), 0);
    EQUAL(get(SHCSR), 0x70008);

    start(NH_CORTEX_M0PLUS);
    event(NH_CPU_LOAD_MISALIGNED, 0x20000001);
    CHECK(said("0x20000001, which is not aligned"));
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);

    start(NH_CORTEX_M4F);
    set(ISER, 8);
    vector(IRQ(3), 0);
    line(3, true);
    CHECK(said("RTC_WKUP has no handler"));
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    EQUAL(get(CFSR), 1 << 17);

    start(NH_CORTEX_M4F);
    X[13] = 0x30000000;
    set(ISER, 2);
    line(1, true);
    CHECK(said("no memory in which an exception could save"));
    /* The interrupt has not begun and waits. HardFault runs until it needs the stack itself. */
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    EQUAL(X[14], 0xfffffff9);
    EQUAL(get(ISPR), 2);
    EQUAL(it.core.locked, 0);
    arm.write(NULL, &it, X[13] - 8, 0, 4);
    set(ICER, 0);
    CHECK(said("locks up"));

    start(NH_CORTEX_M4F);
    X[14] = 0xffffff00;
    set(ISER, 2);
    line(1, true);
    X[14] = 0xfffffff1; /* there is no other handler */
    bx_lr();
    CHECK(said("does not fit"));
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    EQUAL(get(CFSR), 1 << 18);
}

/* Armv7-M, B3.4: bits of lines that do not exist read as 0 and ignore what is written. Clearing them all is
 * how many programs begin; to enable one is a mistake. */
static void lines_that_do_not_exist(void) {
    start(NH_CORTEX_M4F);
    set(ISER, 2);
    for (uint32_t word = 0; word < 8; word++) {
        set(ICER + 4 * word, ~0u);
        set(0xe000e280u + 4 * word, ~0u);
    }
    EQUAL(faults(), 0);
    EQUAL(get(ISER), 0);
    set(ISER + 12, 1u << 6);
    CHECK(said("no line 102"));
    set(0xe000e200u + 12, 1u << 7);
    CHECK(said("no line 103"));

    /* Armv7-M, table B3-8: 16 words of each of the five, and 124 of priorities. CMSIS names the same for the
     * Cortex-M33, and programs that begin after a loader clear all of them. */
    for (int i = 0; i < 2; i++) {
        nh_cortex_kind core = i ? NH_CORTEX_M33 : NH_CORTEX_M4F;
        start(core);
        for (uint32_t word = 0; word < 16; word++) {
            set(ICER + 4 * word, ~0u);
            set(ICPR + 4 * word, ~0u);
            EQUAL(get(ICER + 4 * word), 0);
            EQUAL(get(ISPR + 4 * word), 0);
            EQUAL(get(IABR + 4 * word), 0);
        }
        for (uint32_t word = 0; word < 124; word++)
            set(IPR + 4 * word, 0);
        set(IPR + 476, 0xf0f0f0f0);
        EQUAL(get(IPR + 476), 0);
        /* The function of CMSIS that sets one takes a byte: Klipper sets all that there could be. */
        for (uint32_t line = 0; line < 496; line++)
            set8(IPR + line, 0xf0);
        EQUAL(get(IPR + 476), 0);
        EQUAL(faults(), 0);
        set(ISER + 32, 1);
        CHECK(said("no line 256"));
    }
}

static void keeps_users_out(void) {
    start(NH_CORTEX_M4F);
    X[0] = 1;
    core(NH_CORTEX_MSR, 20, 0);
    csr(NH_CORTEX_PRIMASK, NH_CSR_SET, 1);
    EQUAL(it.core.primask, 0);
    X[0] = 0;
    core(NH_CORTEX_MSR, 20, 0);
    EQUAL(it.core.control, 1);
    set(ISER, 1);
    CHECK(said("unprivileged"));
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    EQUAL(it.core.enabled[0], 0);
}

/* v8-M: what EXC_RETURN is on a core that knows no secure state, and what it is on one that does. */
static void tells_its_state(void) {
    for (int known = 0; known < 2; known++) {
        arm.secure = known;
        arm.cpuid = 0x410fd214;
        start(NH_CORTEX_M33);
        EQUAL(get(0xe000ed00u), 0x410fd214);
        EQUAL(get(CCR), 0x201);
        set(ISER, 3);
        set(IPR, 0x4080);
        /* The program is on the other stack. */
        it.core.banked_sp = RAM + 0x800;
        X[0] = 2;
        core(NH_CORTEX_MSR, 20, 0);
        EQUAL(X[13], RAM + 0x800);
        line(0, true);
        EQUAL(X[14], known ? 0xfffffffd : 0xffffffbc);
        EQUAL(X[13], STACK);
        work(50);
        line(1, true);
        EQUAL(it.core.ipsr, IRQ(1));
        EQUAL(X[14], known ? 0xfffffff1 : 0xffffffb0);
        line(1, false);
        bx_lr();
        EQUAL(it.core.ipsr, IRQ(0));
        line(0, false);
        X[14] = known ? 0xfffffffd : 0xffffffbc;
        bx_lr();
        EQUAL(it.core.ipsr, 0);
        EQUAL(X[13], RAM + 0x800);
        EQUAL(it.core.control, 2);
        EQUAL(faults(), 0);
        /* What belongs to the other kind of core is refused. */
        line(0, true);
        X[14] = known ? 0xffffffbc : 0xfffffffd;
        bx_lr();
        CHECK(said("does not fit"));
        EQUAL(get(CFSR), 1 << 18);
    }
    arm.secure = false;
}

/* v8-M: a limit counts for its own stack alone, and CCR.STKOFHFNMIGN takes it from HardFault and NMI. */
static void watches_its_stacks(void) {
    start(NH_CORTEX_M33);
    X[0] = RAM + 0x1007;
    core(NH_CORTEX_MSR, 10, 0);
    X[0] = RAM + 0x2000;
    core(NH_CORTEX_MSR, 11, 0);
    core(NH_CORTEX_MRS, 10, 1);
    EQUAL(X[1], RAM + 0x1000);
    EQUAL(it.core.cpu.traps, NH_TRAP_STACK);
    EQUAL(X[NH_LIMIT_REGISTER], RAM + 0x1000);
    it.core.banked_sp = RAM + 0x2100;
    X[0] = 2;
    core(NH_CORTEX_MSR, 20, 0);
    EQUAL(X[NH_LIMIT_REGISTER], RAM + 0x2000);
    event(NH_CPU_STACK, RAM + 0x1ff8);
    CHECK(said("would go to 0x20001ff8 at 0x08000400, below its limit 0x20002000"));
    EQUAL(it.core.ipsr, NH_CORTEX_HARDFAULT);
    EQUAL(get(CFSR), 1 << 20);
    EQUAL(X[NH_LIMIT_REGISTER], RAM + 0x1000);
    set(CCR, 0x601);
    EQUAL(it.core.cpu.traps, 0);
    bx_lr();
    EQUAL(X[NH_LIMIT_REGISTER], RAM + 0x2000);
    EQUAL(it.core.cpu.traps, NH_TRAP_STACK);
    /* No other core has these registers. */
    start(NH_CORTEX_M4F);
    core(NH_CORTEX_MRS, 10, 1);
    CHECK(said("special register 10"));
}

/* PM0056, 4.4.2 and 4.4.7: release r1p1 of the Cortex-M3, which has no unit for floating point. */
static void is_an_early_m3(void) {
    start(NH_CORTEX_M3);
    EQUAL(get(0xe000ed00), 0x411fc231);
    X[13] = STACK - 12;
    PC = CODE;
    set(ISER, 2);
    line(1, true);
    EQUAL(X[13], STACK - 44);
    EQUAL(ram(STACK - 44 + 28) >> 9 & 1, 0);
    line(1, false);
    bx_lr();
    EQUAL(X[13], STACK - 12);
    /* A program may ask for what later ones do from the beginning. */
    set(CCR, 0x200);
    EQUAL(get(CCR), 0x200);
    line(1, true);
    EQUAL(X[13], STACK - 48);
    EQUAL(ram(STACK - 48 + 28) >> 9 & 1, 1);
    EQUAL(faults(), 0);
    EQUAL(it.core.cpu.no_float, 0);
    X[0] = 7;
    core(NH_CORTEX_MSR, 20, 0);
    EQUAL(it.core.control & 4, 0);
    get(CPACR);
    CHECK(said("a register of the core that is not modelled or does not exist"));
    set(FPCCR, 0);
    CHECK(said("a register of the core that is not modelled or does not exist"));
}

/* PM0223 4.5 for a Cortex-M0+: eight regions, of 256 bytes at the least, and RASR has no TEX. The other cores are
 * compared with QEMU, in arm_firmware.rs. */
static void keeps_the_regions(void) {
    start(NH_CORTEX_M0PLUS);
    EQUAL(get(0xe000ed90), 0x800);
    EQUAL(get(0xe000ed94), 0);
    set(0xe000ed98, 3);
    set(0xe000ed9c, 0x200012ef); /* without VALID */
    set(0xe000eda0, ~0u);
    EQUAL(get(0xe000ed9c), 0x20001203);
    EQUAL(get(0xe000eda0), 0x1707ff3f);
    set(0xe000ed9c, 0x20004015);
    EQUAL(get(0xe000ed98), 5);
    EQUAL(get(0xe000ed9c), 0x20004005);
    EQUAL(get(0xe000eda0), 0);
    set(0xe000ed94, 6);
    EQUAL(notes, 0);
    set(0xe000ed94, ~0u);
    EQUAL(notes, 1);
    EQUAL(get(0xe000ed94), 7);
    EQUAL(faults(), 0);
    get(0xe000eda4);
    CHECK(said("a register of the core that is not modelled or does not exist"));
    set(0xe000ed98, 8);
    CHECK(said("no region 8"));
    EQUAL(get(0xe000ed98), 5);
    set(0xe000ed9c, 0x2000401f);
    CHECK(said("no region 15"));
    EQUAL(get(0xe000ed9c), 0x20004005);
    /* A reset switches it off. */
    nh_cortex_reset(NULL, &arm, &it, 0);
    EQUAL(get(0xe000ed94), 0);
}

int main(void) {
    resets_as_told();
    takes_an_interrupt();
    leaves_an_it_block();
    nests_by_priority();
    arrives_late();
    masks();
    has_two_stacks();
    saves_floats();
    ticks();
    counts_cycles();
    follows_at_once();
    is_an_early_m3();
    sleeps_and_wakes();
    tells_faults();
    tells_its_state();
    watches_its_stacks();
    lines_that_do_not_exist();
    keeps_users_out();
    keeps_the_regions();
    puts("ok");
}
