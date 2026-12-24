/* rmt.c - pulses for lamps with one wire, by channel 0 of the remote control peripheral (TRM chapter 33).
 *
 * It sends from a ring of 192 words, one for each bit, that is filled while it sends. Where it is follows
 * from the time: both count periods of the same 80 MHz. */
#include "hal.h"
#include "irq.h"

enum {
    RING = 192,    /* all four blocks: nobody receives */
    SPARE = 4,     /* so many bits are left between the one that is sent and those that are written */
    SHORTEST = 12, /* 150 ns; TRM 33.3.2 asks for more than 137.5 */
};

/* A bit whose first `high` of `period` ticks are high. A length of 0 would be the end. */
static uint32_t pulse(uint32_t high, uint32_t period) {
    if (!high || high == period) {
        uint32_t level = high ? RMT_HIGH | RMT_HIGH << 16 : 0;
        return level | period / 2 | (period - period / 2) << 16;
    }
    return RMT_HIGH | high | (period - high) << 16;
}

static int send(uint8_t (*next)(void *state), void *state, size_t n, const uint32_t codes[2], uint32_t period) {
    size_t written = 0;
    int e = HAL_OK;
    for (; written < RING / 8 && written < n; written++) {
        uint8_t byte = next(state);
        for (int bit = 0; bit < 8; bit++)
            RMT_RAM(8 * written + (uint32_t)bit) = codes[byte >> (7 - bit) & 1];
    }
    if (written < RING / 8)
        RMT_RAM(8 * written) = 0;

    uint32_t before = hal_irq_off();
    uint32_t due = cycles_now() + RING * period; /* when the word after the last one of the ring is sent */
    RMT_CH0CONF0 |= TX_START;
    hal_irq_on(before);
    for (uint32_t at = 0; written >= RING / 8; at = (at + 8) % RING) {
        bool last = written == n;
        while ((int32_t)(due - cycles_now()) > (int32_t)((RING - 8 - SPARE) * period)) {
        }
        uint8_t byte = last ? 0 : next(state);
        if (last)
            RMT_RAM(at) = 0;
        for (int bit = 0; bit < 8 && !last; bit++)
            RMT_RAM(at + (uint32_t)bit) = codes[byte >> (7 - bit) & 1];
        if ((int32_t)(due - cycles_now()) < (int32_t)(SPARE * period))
            e = HAL_ELATE;
        if (e || last)
            break;
        due += 8 * period;
        written++;
    }
    /* An end wherever it reads next: TX_STOP would cut a pulse, and half a pulse is something else to a lamp. */
    for (uint32_t i = 0; e && i < RING; i++)
        RMT_RAM(i) = 0;
    while (!(RMT_INT_RAW & CH0_TX_END)) {
    }
    return e;
}

int hal_pulses_from(hal_pwm out, uint8_t (*next)(void *state), void *state, size_t n, uint32_t zero_ns, uint32_t one_ns,
                    uint32_t period_ns) {
    if (n >> 28 || period_ns < 800 || period_ns > 100000000 || zero_ns > period_ns || one_ns > period_ns)
        return HAL_ERANGE;
    /* A length has 15 bits. */
    uint32_t high = zero_ns > one_ns ? zero_ns : one_ns, low = period_ns - (zero_ns < one_ns ? zero_ns : one_ns);
    uint32_t divider = (high > low ? high : low) / 25 * 2 / 32766 + 1;
    uint32_t tick = 25 * divider; /* 0.5 ns */
    uint32_t period = (2 * period_ns + tick / 2) / tick, codes[2];
    for (int i = 0; i < 2; i++) {
        high = (2 * (i ? one_ns : zero_ns) + tick / 2) / tick;
        if ((high && high * divider < SHORTEST) || (high < period && (period - high) * divider < SHORTEST))
            return HAL_ERANGE;
        codes[i] = pulse(high, period);
    }
    pwm_begin(out);
    if (!n)
        return HAL_OK;

    hal_unit_on(PERIP_RMT);
    RMT_SYS_CONF = APB_FIFO_MASK | SCLK_SEL_APB | SCLK_ACTIVE;
    /* The output rests low. */
    RMT_CH0CONF0 = MEM_TX_WRAP_EN | IDLE_OUT_EN | divider << 8 | 4u << 16 | MEM_RD_RST | CONF_UPDATE;
    hal_pin_output(out.pin, SIGNAL_RMT);
    int e = send(next, state, n, codes, period * divider);
    hal_pin_output(out.pin, SIGNAL_LEDC + out.channel);
    return e;
}

static uint8_t next_of(void *data) {
    const uint8_t **at = data;
    return *(*at)++;
}

int hal_pulses(hal_pwm out, const uint8_t *data, size_t n, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    return hal_pulses_from(out, next_of, &data, n, zero_ns, one_ns, period_ns);
}
