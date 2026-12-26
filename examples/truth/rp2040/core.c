/* core.c - what instructions, interrupts and the two clocks that count take: Cortex-M0+, from RAM alone. */
#include "truth.h"

/* ---------------------------------------------------------- instructions */

typedef uint32_t block(void *p, uint32_t x, uint32_t y);

/* Cycles from in front of the first to behind the last of `count` times `body`. r0 to r2 hold the arguments, r3, r6 and
 * r7 are free. At 7 and 9 stand functions to call. */
#define BLOCK(name, count, body)                                                                                       \
    __attribute__((naked, noinline, used)) static uint32_t name(                                                       \
        __attribute__((unused)) void *p, __attribute__((unused)) uint32_t x, __attribute__((unused)) uint32_t y) {     \
        __asm__(".syntax unified\n push {r4-r7, lr}\n ldr r4, 8f\n b 1f\n .balign 4\n"                                 \
                "1: ldr r5, [r4]\n .rept " #count "\n" body "\n .endr\n ldr r7, [r4]\n subs r0, r5, r7\n"              \
                " lsls r0, r0, #8\n lsrs r0, r0, #8\n pop {r4-r7, pc}\n .balign 4\n"                                   \
                "7: push {r6, lr}\n pop {r6, pc}\n 9: bx lr\n .balign 4\n 8: .word 0xe000e018");                       \
    }

#define BLOCKS(X)                                                                                                      \
    X(nothing, "")                                                                                                     \
    X(nop, "nop")                                                                                                      \
    X(adds, "adds r3, r1, r2")                                                                                         \
    X(chain, "adds r3, r3, r2")                                                                                        \
    X(lsls_by, "lsls r3, r2")                                                                                          \
    X(muls, "muls r3, r1, r3")                                                                                         \
    X(cmp, "cmp r1, r2")                                                                                               \
    X(sxth, "sxth r3, r1")                                                                                             \
    X(rev, "rev r3, r1")                                                                                               \
    X(adr, "adr r3, 8f")                                                                                               \
    X(ldrb, "ldrb r3, [r0, #1]")                                                                                       \
    X(ldrh, "ldrh r3, [r0, #2]")                                                                                       \
    X(strb, "strb r1, [r0, #1]")                                                                                       \
    X(ldr_use, "ldr r3, [r0]\n adds r3, r3, r1")                                                                       \
    X(str_ldr, "str r1, [r0]\n ldr r3, [r0]")                                                                          \
    X(ldr_pc, "ldr r3, 8f")                                                                                            \
    X(ldm1, "ldmia r0!, {r3}\n subs r0, #4")                                                                           \
    X(ldm3, "ldmia r0!, {r3, r6, r7}\n subs r0, #12")                                                                  \
    X(stm3, "stmia r0!, {r1, r2, r3}\n subs r0, #12")                                                                  \
    X(push_pop_1, "push {r1}\n pop {r3}")                                                                              \
    X(push_pop_2, "push {r1, r2}\n pop {r3, r6}")                                                                      \
    X(push_pop_4, "push {r0, r1, r2, r3}\n pop {r0, r1, r2, r3}")                                                      \
    X(not_taken, "cmp r1, r1\n bne 1f\n 1:")                                                                           \
    X(taken, "b 1f\n 1:")                                                                                              \
    X(taken_over_1, "b 1f\n nop\n 1:")                                                                                 \
    X(taken_over_2, "b 1f\n nop\n nop\n 1:")                                                                           \
    X(taken_if, "cmp r1, r1\n beq 1f\n nop\n 1:")                                                                      \
    X(call_bx, "bl 9f")                                                                                                \
    X(call_push_pop, "bl 7f")                                                                                          \
    X(mrs, "mrs r3, primask")                                                                                          \
    X(cps, "cpsid i")                                                                                                  \
    X(dsb, "dsb")                                                                                                      \
    X(isb, "isb")

#define ONE(name, body) BLOCK(block_##name, 32, body)
BLOCKS(ONE)
BLOCK(block_ldr, 32, "ldr r3, [r0]")
BLOCK(block_str, 32, "str r1, [r0]")
/* A write waits for the one before it, if the bus holds one back. */
BLOCK(block_str_nops, 32, "str r1, [r0]\n nop\n nop\n nop\n nop")

static uint32_t cell[4];

static void instructions(void) {
    enum { NEEDED = 1 << 2 | 1 << RESET_PIO0 | 1 << RESET_UART0 | 1 << RESET_USBCTRL };
    CLEAR(RESETS_RESET) = NEEDED;
    UNTIL("reset", (REG(RESETS_DONE) & NEEDED) == NEEDED)
    static const struct {
        const char *name;
        block *run;
    } blocks[] = {
#define ROW(name, body) {#name, block_##name},
        BLOCKS(ROW)};
    for (uint32_t i = 0; i < COUNT(blocks); i++) {
        uint32_t old = io_irq_off();
        uint32_t took = blocks[i].run(cell, 77, 7);
        io_irq_restore(old);
        say2("run32_", blocks[i].name, took);
    }
    /* What can be read or written without anything happening, on every bus of DS figure 5 */
    static const struct {
        const char *name;
        uint32_t address, value;
        bool writes, many; /* many: three words there can be read and written at once */
    } places[] = {
        {"sram", 0, 1, true, false},
        {"sram_4", 0x20040000, 1, true, true},
        {"rom", 0x00000010, 0, false, false},
        {"sio", 0xd0000014, 0, true, false},              /* GPIO_OUT_SET, no bit */
        {"sio_in", 0xd0000004, 0, false, false},          /* GPIO_IN */
        {"apb_watchdog", 0x4005800c, 1, true, true},      /* SCRATCH0 */
        {"apb_timer", 0x40054028, 0, false, false},       /* TIMERAWL */
        {"apb_uart", 0x40034024, 1, true, false},         /* UARTIBRD */
        {"apb_set", 0x4005a00c, 0, true, false},          /* SCRATCH0, no bit more */
        {"ahb_dma", 0x50000000, 0x20000000, true, false}, /* CH0_READ_ADDR */
        {"ahb_pio", 0x502000d0, 0x000c0000, true, false}, /* SM0_SHIFTCTRL */
        {"ahb_usb", 0x50100000, 1, true, true},           /* memory of the USB unit */
        {"ppb", 0xe000ed1c, 0, true, false},              /* SHPR2 */
    };
    for (uint32_t i = 0; i < COUNT(places); i++) {
        void *at = places[i].address || i ? (void *)places[i].address : cell;
        uint32_t old = io_irq_off();
        uint32_t read = block_ldr(at, 0, 0);
        uint32_t written = places[i].writes ? block_str(at, places[i].value, 0) : 0;
        uint32_t spaced = places[i].writes ? block_str_nops(at, places[i].value, 0) : 0;
        io_irq_restore(old);
        say2("run32_ldr_", places[i].name, read);
        if (places[i].many) {
            old = io_irq_off();
            uint32_t three = block_ldm3(at, 0, 0), three_out = block_stm3(at, 0, 0);
            io_irq_restore(old);
            say2("run32_ldm3_", places[i].name, three);
            say2("run32_stm3_", places[i].name, three_out);
        }
        if (places[i].writes) {
            say2("run32_str_", places[i].name, written);
            say2("run32_str_4_nop_", places[i].name, spaced);
        }
    }
    /* DIV_UDIVIDEND to DIV_SDIVIDEND, which reading leaves as they are */
    uint32_t old = io_irq_off(), three = block_ldm3((void *)0xd0000060, 0, 0);
    io_irq_restore(old);
    say("run32_ldm3_sio", three);
}

/* ------------------------------------------------------ divider of SIO */

/* r0: the block SIO. After the divisor `n` cycles pass, then CSR is read: its bit 0 says that the result stands. */
#define READY_AFTER(n)                                                                                                 \
    __attribute__((naked, noinline, used)) static uint32_t ready_after_##n(__attribute__((unused)) uint32_t sio,       \
                                                                           __attribute__((unused)) uint32_t x,         \
                                                                           __attribute__((unused)) uint32_t y) {       \
        __asm__(".syntax unified\n str r1, [r0, #0x60]\n str r2, [r0, #0x64]\n .rept " #n "\n nop\n .endr\n"           \
                " ldr r0, [r0, #0x78]\n bx lr");                                                                       \
    }
READY_AFTER(0)
READY_AFTER(5)
READY_AFTER(6)
READY_AFTER(7)
READY_AFTER(8)
READY_AFTER(9)

/* As pico-sdk and every other program do it: eight cycles, spent in branches */
BLOCK(block_divide, 32,
      "str r1, [r0, #0x60]\n str r2, [r0, #0x64]\n b 1f\n 1: b 1f\n 1: b 1f\n 1: b 1f\n 1: ldr r3, [r0, #0x74]\n"
      " ldr r3, [r0, #0x70]")

static uint32_t divided(uint32_t x, uint32_t y, bool sign, uint32_t *rest) {
    REG(sign ? 0xd0000068 : 0xd0000060) = x;
    REG(sign ? 0xd000006c : 0xd0000064) = y;
    UNTIL("divider", REG(0xd0000078) & 1)
    *rest = REG(0xd0000074);
    return REG(0xd0000070);
}

static void divider(void) {
    static uint32_t (*const all[])(uint32_t, uint32_t, uint32_t) = {ready_after_0, ready_after_5, ready_after_6,
                                                                    ready_after_7, ready_after_8, ready_after_9};
    static const char *const names[] = {"0", "5", "6", "7", "8", "9"};
    for (uint32_t i = 0; i < COUNT(all); i++) {
        uint32_t rest;
        divided(1, 1, false, &rest);
        say2("divider_ready_after_nops_", names[i], all[i](0xd0000000, 0xfffffff1, 3) & 1);
    }
    say("run32_divisions", block_divide((void *)0xd0000000, 0xfffffff1, 3));
    static const struct {
        const char *name;
        uint32_t x, y;
        bool sign;
    } odd[] = {{"7_by_0", 7, 0, false},
               {"7_by_0_signed", 7, 0, true},
               {"minus_7_by_0", (uint32_t)-7, 0, true},
               {"minus_7_by_2", (uint32_t)-7, 2, true},
               {"least_by_minus_1", 0x80000000, (uint32_t)-1, true}};
    for (uint32_t i = 0; i < COUNT(odd); i++) {
        uint32_t rest, quotient = divided(odd[i].x, odd[i].y, odd[i].sign, &rest);
        say2("quotient_", odd[i].name, quotient);
        say2("rest_", odd[i].name, rest);
    }
}

/* ------------------------------------------------------------ interrupts */

/* Two that no unit has, DS 2.3.2; the vectors behind those of the chip. */
enum { FIRST = 30, SECOND = 31, VECTORS = 48 };
__attribute__((aligned(256))) static uint32_t vectors[VECTORS];

/* SysTick at the first and at the last instruction of each */
static volatile uint32_t stamps[4];

#define HANDLER(name, offset)                                                                                          \
    __attribute__((naked, used)) static void name(void) {                                                              \
        __asm__(".syntax unified\n ldr r0, 1f\n ldr r1, [r0]\n ldr r2, 2f\n str r1, [r2, #" #offset "]\n"              \
                " ldr r1, [r0]\n str r1, [r2, #" #offset " + 4]\n bx lr\n .balign 4\n"                                 \
                "1: .word 0xe000e018\n 2: .word stamps");                                                              \
    }
HANDLER(first_handler, 0)
HANDLER(second_handler, 8)

/* r0: ISPR, r1: which. Leaves SysTick from in front of it in `to[0]`, and from behind the interrupted instructions in
 * `to[1]`. */
__attribute__((naked, noinline, used)) static void pend(__attribute__((unused)) uint32_t ispr,
                                                        __attribute__((unused)) uint32_t which,
                                                        __attribute__((unused)) uint32_t *to) {
    __asm__(".syntax unified\n push {r4-r7, lr}\n ldr r4, 1f\n b 2f\n .balign 4\n"
            "2: ldr r5, [r4]\n str r1, [r0]\n .rept 8\n nop\n .endr\n ldr r6, [r4]\n"
            " str r5, [r2]\n str r6, [r2, #4]\n pop {r4-r7, pc}\n .balign 4\n 1: .word 0xe000e018");
}

/* When SysTick passes 0 the core sleeps, with interrupts off; how many cycles later it goes on. */
__attribute__((noinline)) static uint32_t wake(void) {
    enum { PERIOD = 999 };
    uint32_t old = io_irq_off();
    REG(SYST_CSR) = 0;
    REG(SYST_RVR) = PERIOD;
    REG(SYST_CVR) = 0;
    REG(0xe000ed04) = BIT(25); /* no SysTick pends */
    uint32_t after;
    __asm__ volatile("movs %0, #7\n str %0, [%1]\n dsb\n wfi\n ldr %0, [%1, #8]" : "=&l"(after) : "l"(SYST_CSR));
    REG(SYST_CSR) = 0;
    REG(0xe000ed04) = BIT(25);
    REG(SYST_RVR) = 0xffffff;
    REG(SYST_CVR) = 0;
    REG(SYST_CSR) = 5;
    io_irq_restore(old);
    return PERIOD - after;
}

static void interrupts(void) {
    const uint32_t *old = (const uint32_t *)REG(0xe000ed08);
    for (uint32_t i = 0; i < VECTORS; i++)
        vectors[i] = i < 16 + 26 ? old[i] : 0;
    vectors[16 + FIRST] = (uint32_t)first_handler;
    vectors[16 + SECOND] = (uint32_t)second_handler;
    REG(0xe000ed08) = (uint32_t)vectors;
    __asm__ volatile("dsb");
    REG(NVIC_ISER(FIRST)) = BIT(FIRST) | BIT(SECOND);
    uint32_t frame[2];
    pend(NVIC_ISPR(FIRST), BIT(FIRST), frame);
    say("into_interrupt", between(frame[0], stamps[0]));
    say("out_of_interrupt", between(stamps[1], frame[1]));
    pend(NVIC_ISPR(FIRST), BIT(FIRST) | BIT(SECOND), frame);
    say("into_first_of_two", between(frame[0], stamps[0]));
    say("from_first_to_second", between(stamps[1], stamps[2]));
    say("out_of_second", between(stamps[3], frame[1]));
    REG(0xe000e180) = BIT(FIRST) | BIT(SECOND);
    REG(0xe000ed08) = (uint32_t)old;
    __asm__ volatile("dsb");
    say("wakes_after", wake());
}

/* ------------------------------------------------------ SysTick and TIMER */

/* The start of a microsecond */
static uint32_t edge(void) {
    uint32_t was = REG(TIMER_RAWL), is;
    while ((is = REG(TIMER_RAWL)) == was) {
    }
    return is;
}

static void clocks_agree(void) {
    uint32_t steps[64], before, after, old = io_irq_off();
    edge();
    before = now();
    for (uint32_t i = 0; i < COUNT(steps); i++) {
        uint32_t t = REG(TIMER_RAWL);
        while (REG(TIMER_RAWL) == t) {
        }
        after = now();
        steps[i] = between(before, after);
        before = after;
    }
    io_irq_restore(old);
    say_range("cycles_in_a_microsecond", steps, COUNT(steps));

    uint32_t from = edge(), first = now(), to = from;
    while (REG(TIMER_RAWL) - from < 100000) {
    }
    say("cycles_in_100_ms", between(first, now()));
    /* The same with the core asleep most of the time */
    from = edge();
    first = now();
    hal_sleep_ms(50);
    to = edge();
    uint32_t systick = between(first, now());
    say("cycles_asleep_by_timer", (to - from) * PER_US);
    say("cycles_asleep_by_systick", systick);
    uint32_t low = REG(0x4005400c), high = REG(0x40054008); /* TIMELR keeps the other half still */
    say("timer_high_half", high);
    say("timer_halves_agree", REG(TIMER_RAWL) - low < 100);
}

void ask_core(void) {
    instructions();
    divider();
    interrupts();
    clocks_agree();
}
