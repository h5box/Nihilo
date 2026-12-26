/* hal_pulses.c - hal_pulses() and hal_pulses_from() of hal.h for the RP2350, by a state
 * machine of PIO2 (DS 11), and for the RP2040, by one of PIO0. The other machines are left alone.
 *
 * Its program is written for each call, because the lengths of an instruction are part of it. The machine has
 * three lengths to keep: that of the shorter pulse is in the program, how much longer the other one is lies in ISR,
 * and the rest of the period in Y. X counts them down. */
#include "hal_timer.h"
#include <rp2.h>

#define PIO_CTRL (PULSES_PIO + 0x00)
#define PIO_FSTAT (PULSES_PIO + 0x04)
#define PIO_FDEBUG (PULSES_PIO + 0x08)
#define PIO_TXF (PULSES_PIO + 0x10)
#define PIO_CODE(n) (PULSES_PIO + 0x48 + 4 * (n))
#define PIO_CLKDIV (PULSES_PIO + 0xc8)
#define PIO_EXECCTRL (PULSES_PIO + 0xcc)
#define PIO_SHIFTCTRL (PULSES_PIO + 0xd0)
#define PIO_INSTR (PULSES_PIO + 0xd8)
#define PIO_PINCTRL (PULSES_PIO + 0xdc)
#define ENABLED BIT(0)  /* in CTRL, of machine 0 */
#define RESTARTS BIT(4) /* which empties ISR */
#define DIVIDER_RESTARTS BIT(8)
#define TX_FULL BIT(16)    /* in FSTAT */
#define TX_STALLED BIT(24) /* in FDEBUG */
#define AUTOPULL BIT(17)   /* in SHIFTCTRL, after 32 bits, the most significant first */
#define JOINED BIT(30)     /* all eight words of the FIFOs are for what is sent */
enum { FUNCTION_PWM = 4 };
enum { PWM_CSR = 0x00, PWM_DIV = 0x04, PWM_CC = 0x0c, PWM_TOP = 0x10 };

/* DS 11.4 */
enum {
    JMP = 0x0000,
    JMP_X_IS_0 = 0x0020,
    JMP_COUNTS_X = 0x0040, /* X + 1 times, when it jumps to itself */
    OUT_X_1 = 0x6021,
    OUT_NOWHERE = 0x6060,
    PULL = 0x80a0,
    MOV_X_Y = 0xa022,
    MOV_X_ISR = 0xa026,
    NOP = 0xa042,
    MOV_Y_OSR = 0xa047,
    MOV_ISR_OSR = 0xa0c7,
    SET_PIN = 0xe000,
    SET_X = 0xe020,
    SET_OUTPUT = 0xe081,
};
#define LASTING(ticks) (((ticks) - 1) << 8) /* 1 to 32 of them */
enum { IMMEDIATE = 1024, LAST = 5 };        /* ticks that high() can do, and those that the end of a period takes */

typedef struct {
    uint32_t shorter, more, rest; /* ticks; all of them are a period */
    uint32_t divider;             /* cycles of a tick */
    bool zero_is_longer;
} train;

static bool plan(train *t, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    if (period_ns < 800 || period_ns > 100000000 || zero_ns > period_ns || one_ns > period_ns)
        return false;
#define CYCLES(ns) ((uint32_t)(((uint64_t)(ns) * PER_US + 500) / 1000))
    uint32_t zero = CYCLES(zero_ns), one = CYCLES(one_ns);
    uint32_t shorter = zero < one ? zero : one, longer = zero < one ? one : zero;
    if (!shorter)
        return false;
    uint32_t divider = t->divider = (shorter - 1) / IMMEDIATE + 1;
#define TICKS_OF(cycles) (((cycles) + divider / 2) / divider)
    uint32_t period = TICKS_OF(CYCLES(period_ns));
    t->shorter = TICKS_OF(shorter);
    t->more = TICKS_OF(longer) - t->shorter;
    t->rest = period - TICKS_OF(longer);
    t->zero_is_longer = zero > one;
    return period >= TICKS_OF(longer) + LAST;
}

static uint32_t code(uint32_t at, uint32_t instruction) {
    io_put(PIO_CODE(at), instruction);
    return at + 1;
}

/* The output rises and stays there for so many ticks. */
static uint32_t high(uint32_t at, uint32_t ticks) {
    if (ticks <= 32)
        return code(at, (SET_PIN | 1) + LASTING(ticks));
    if (ticks == 33)
        return code(code(at, SET_PIN | 1), NOP + LASTING(32));
    uint32_t rounds = (ticks - 2) / 32, others = ticks - 32 * rounds; /* 2 to 33 */
    at = code(at, (SET_PIN | 1) + LASTING(others - others / 2));
    at = code(at, (SET_X | (rounds - 1)) + LASTING(others / 2));
    return code(at, (JMP_COUNTS_X | at) + LASTING(32));
}

/* Returns its last instruction but those of the shorter pulse, after which it begins again. */
static uint32_t write_program(const train *t) {
    uint32_t at = code(0, OUT_X_1), branch = at++;
    at = high(at, t->shorter);
    if (t->more > 32) {
        at = code(at, MOV_X_ISR + LASTING(2));
        at = code(at, JMP_COUNTS_X | at);
    } else if (t->more) {
        at = code(at, NOP + LASTING(t->more));
    }
    at = code(at, SET_PIN);
    uint32_t rest = at;
    at = code(at, MOV_X_Y);
    uint32_t last = at;
    at = code(at, JMP_COUNTS_X | at);
    code(branch, JMP_X_IS_0 | (t->more ? at : branch + 1));
    if (!t->more)
        return last;
    at = high(at, t->shorter);
    if (t->more > 32) {
        at = code(at, SET_PIN);
        at = code(at, MOV_X_ISR);
        at = code(at, JMP_COUNTS_X | at);
    } else {
        at = code(at, SET_PIN + LASTING(t->more));
    }
    code(at, JMP | rest);
    return last;
}

typedef struct {
    uint8_t (*next)(void *state);
    void *state;
    size_t left;
    uint32_t inverted;
} source;

/* `n` bytes, at the end of the word */
static uint32_t word(source *s, uint32_t n) {
    uint32_t w = 0;
    for (s->left -= n; n--;)
        w = w << 8 | s->next(s->state);
    return w ^ s->inverted;
}

static void machine_does(uint32_t instruction) {
    io_put(PIO_INSTR, instruction);
}

/* The machine stands before its first bit, with the output low, and has the first word. */
static void set_up(const train *t, hal_pin pin, source *s) {
    if (io_get(RESETS_RESET) & BIT(RESET_PULSES_PIO))
        block_on(RESET_PULSES_PIO);
    io_clear(PIO_CTRL, ENABLED);
    io_set(PIO_CTRL, RESTARTS);
    uint32_t last = write_program(t);
    io_put(PIO_CLKDIV, t->divider << 16);
    io_put(PIO_EXECCTRL, last << 12);
    io_put(PIO_SHIFTCTRL, 0); /* a change of JOINED empties the FIFO */
    io_put(PIO_SHIFTCTRL, JOINED);
    io_put(PIO_PINCTRL, 1u << 26 | (uint32_t)pin << 5);
    machine_does(SET_PIN);
    machine_does(SET_OUTPUT);
    io_put(PIO_TXF, t->more - 3); /* only used if it is more than 32 */
    machine_does(PULL);
    machine_does(MOV_ISR_OSR);
    io_put(PIO_TXF, t->rest - LAST);
    machine_does(PULL);
    machine_does(MOV_Y_OSR);
    /* The odd bytes go first, so that every other word is a whole one. */
    uint32_t odd = (s->left - 1) % 4 + 1;
    io_put(PIO_TXF, word(s, odd));
    machine_does(PULL);
    if (odd < 4)
        machine_does(OUT_NOWHERE | 8 * (4 - odd));
    machine_does(JMP);
    io_put(PIO_SHIFTCTRL, JOINED | AUTOPULL);
}

/* Whether the machine has always had something to send */
static bool feed(source *s, bool slow) {
    while (s->left) {
        if (io_get(PIO_FSTAT) & TX_FULL) {
            if (slow)
                hal_idle();
            continue;
        }
        uint32_t w = word(s, 4), old = io_irq_off();
        io_put(PIO_TXF, w);
        bool waited = io_get(PIO_FDEBUG) & TX_STALLED;
        io_irq_restore(old);
        if (waited)
            return false;
    }
    return true;
}

/* The output rests once the period has ended in which it is. Returns its half of CC. */
static uint32_t parks(hal_pwm out, uint32_t slice, uint32_t shift) {
    uint32_t half = io_get(slice + PWM_CC) & 0xffffu << shift;
    io_clear(slice + PWM_CC, half);
    if (!(io_get(slice + PWM_CSR) & 1))
        return half;
    uint32_t n = BIT(out.pin / 2u % 8);
    bool slow = (uint64_t)(io_get(slice + PWM_TOP) + 1) * io_get(slice + PWM_DIV) / 16 > 2000 * PER_US;
    io_put(PWM_INTR, n);
    while (!(io_get(PWM_INTR) & n))
        if (slow)
            hal_idle();
    return half;
}

int hal_pulses_from(hal_pwm out, uint8_t (*next)(void *state), void *state, size_t n, uint32_t zero_ns, uint32_t one_ns,
                    uint32_t period_ns) {
    train t;
    if (n >> 28 || !plan(&t, zero_ns, one_ns, period_ns))
        return HAL_ERANGE;
    uint32_t slice = PWM_SLICE(out.pin / 2u % 8), shift = 16 * (out.pin % 2u), before = 0;
    if (io_get(RESETS_RESET) & BIT(RESET_PWM))
        block_on(RESET_PWM);
    bool used = (io_get(IO_CTRL(out.pin)) & 31) == FUNCTION_PWM;
    if (used && n)
        before = parks(out, slice, shift);
    if (!n) {
        if (!used) {
            io_clear(slice + PWM_CC, 0xffffu << shift);
            pin_function(out.pin, FUNCTION_PWM, NO_PULL);
        }
        return HAL_OK;
    }

    source s = {.next = next, .state = state, .left = n, .inverted = t.zero_is_longer ? 0xffffffffu : 0};
    set_up(&t, out.pin, &s);
    pin_function(out.pin, FUNCTION_PULSES_PIO, NO_PULL);
    while (s.left && !(io_get(PIO_FSTAT) & TX_FULL))
        io_put(PIO_TXF, word(&s, 4));
    io_put(PIO_FDEBUG, TX_STALLED);
    io_set(PIO_CTRL, ENABLED | DIVIDER_RESTARTS);
    /* 200 pulses are ready, of which an interrupt may take 100, and hal_idle() takes a millisecond. */
    bool slow = period_ns > 10000;
    bool in_time = feed(&s, slow);
    if (in_time) {
        while (!(io_get(PIO_FDEBUG) & TX_STALLED))
            if (slow)
                hal_idle();
        /* It wants the next bit two ticks before the period ends, and a tick more is under way. */
        for (uint32_t start = hal_cycles(); hal_cycles() - start < 3 * t.divider;) {
        }
    }
    io_clear(PIO_CTRL, ENABLED);
    machine_does(SET_PIN);
    if (!used)
        io_clear(slice + PWM_CC, 0xffffu << shift);
    pin_function(out.pin, FUNCTION_PWM, NO_PULL);
    io_set(slice + PWM_CC, before);
    return in_time ? HAL_OK : HAL_ELATE;
}

static uint8_t next_of(void *data) {
    const uint8_t **at = data;
    return *(*at)++;
}

int hal_pulses(hal_pwm out, const uint8_t *data, size_t n, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    return hal_pulses_from(out, next_of, &data, n, zero_ns, one_ns, period_ns);
}
