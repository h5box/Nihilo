/* hal_pwm.c - hal_pwm_set() for the RP2350 (DS 12.5). */
#include "rp2350.h"

enum { CSR = 0x00, DIV = 0x04, CTR = 0x08, CC = 0x0c, TOP = 0x10, ENABLE = 1, FUNCTION_PWM = 4 };

/* Near the end of a period the one that comes could get one of the two new values without the other. */
static void away_from_the_end(uint32_t slice) {
    const uint32_t few = 64 * 16; /* sixteenths of cycles, more than two writes take */
    uint32_t top = io_get(slice + TOP), step = io_get(slice + DIV);
    while ((top - io_get(slice + CTR)) * step < few && top * step > 2 * few) {
    }
}

void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t permille) {
    uint32_t n = out.pin / 2u % 8, slice = PWM_SLICE(n), shift = 16 * (out.pin % 2u);
    uint32_t steps = 0, period = 65535, divider = 16;
    if (hertz) {
        /* In sixteenths, rounded up: a period has 65535 steps at the most, for at 100 % it is high for one more
         * than TOP. */
        uint64_t sixteenths = 16ull * HERTZ / hertz;
        divider = (uint32_t)((sixteenths + 65534) / 65535);
        divider = divider < 16 ? 16 : divider;
        if (divider > 0xfff || hertz > HERTZ / 2)
            return;
        period = (uint32_t)((sixteenths + divider / 2) / divider);
        steps = permille >= 1000 ? period : (uint32_t)(((uint64_t)period * permille + 500) / 1000);
    }
    if (io_get(RESETS_RESET) & BIT(RESET_PWM))
        block_on(RESET_PWM);
    uint32_t old = io_irq_off();
    bool runs = io_get(slice + CSR) & ENABLE;
    if (runs && hertz)
        away_from_the_end(slice);
    if (hertz) {
        io_put(slice + TOP, period - 1);
        io_put(slice + DIV, divider);
    }
    /* Low until the period ends, as nothing has been compared with yet */
    if ((io_get(IO_CTRL(out.pin)) & 31) != FUNCTION_PWM)
        pin_function(out.pin, FUNCTION_PWM, NO_PULL);
    io_change(slice + CC, 0xffffu << shift, steps << shift);
    if (!runs) {
        /* DS 12.5.2.6: the new values count from the end of a period on. So the first one, which would last for 65536
         * steps, begins at its last. */
        io_put(PWM_INTR, BIT(n));
        io_put(slice + CTR, 0xffff);
        io_put(slice + CSR, ENABLE);
        turns(PWM_INTR, BIT(n), BIT(n), 500);
    }
    io_irq_restore(old);
}
