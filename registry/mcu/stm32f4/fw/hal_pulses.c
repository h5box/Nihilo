/* hal_pulses.c - hal_pulses() and hal_pulses_from() of hal.h. RM is RM0090 Rev 23.
 *
 * Whenever a period of the timer ends, it takes over the length of the next pulse and asks the DMA
 * for the one after it (RM 17.4.4 and 18.4.4, UDE), so there is a whole period to fetch that. The lengths
 * lie in a ring; main() fills the half that the DMA has left. Of that half the stream has read the first
 * length ahead (RM 10.3.13), which was filled in the round before. */
#include "stm32.h"

/* Where the update of a timer goes, RM tables 43 and 44. Nothing else here uses these streams. TIM9 to TIM14
 * ask for no DMA. */
typedef struct {
    uint8_t unit, stream, channel, irq;
} route;
static const route routes[] = {
    [HAL_TIM1] = {2, 5, 6, 68}, [HAL_TIM2] = {1, 1, 3, 12}, [HAL_TIM3] = {1, 2, 5, 13},
    [HAL_TIM4] = {1, 6, 2, 17}, [HAL_TIM5] = {1, 0, 6, 11}, [HAL_TIM8] = {2, 1, 7, 57},
};
static route now; /* of the present call */
#define DMA (0x40026000u + 0x400u * (now.unit - 1u))
#define DMA_ISR (DMA + 0x00 + 4u * (now.stream >> 2))
#define DMA_IFCR (DMA + 0x08 + 4u * (now.stream >> 2))
#define FLAGS_AT ((now.stream & 1) * 6 + (now.stream & 2) * 8) /* RM 10.5.1 */
#define ALL_FLAGS 0x3du
#define DONE BIT(5)
#define HALF_DONE BIT(4)
#define DMA_CR (DMA + 0x10 + 0x18u * now.stream)
#define DMA_NDTR (DMA_CR + 0x04)
#define DMA_PAR (DMA_CR + 0x08)
#define DMA_M0AR (DMA_CR + 0x0c)
#define DMA_EN BIT(0)
/* EN, HTIE, TCIE, to the peripheral, CIRC, MINC, words and the highest priority. The registers of TIM2 and
 * TIM5 have 32 bits, and a bus would write 16 to both halves of them (RM 2.1). */
#define RUNNING (DMA_EN | BIT(3) | BIT(4) | 1u << 6 | BIT(8) | BIT(10) | 2u << 11 | 2u << 13 | 3u << 16)
#define UDE BIT(8) /* in TIMx_DIER */

enum { RING = 256, HALF = RING / 2 };
static uint32_t ring[RING];

/* Halves that the DMA has been through. Its two flags come in turns: one of them alone means one half, and
 * both mean two at least, which is too late however many they are. */
static volatile uint32_t halves;
static volatile bool news;

static void half_over(void) {
    uint32_t flags = io_get(DMA_ISR) >> FLAGS_AT & (DONE | HALF_DONE);
    io_put(DMA_IFCR, flags << FLAGS_AT);
    halves += (flags & DONE ? 1 : 0) + (flags & HALF_DONE ? 1 : 0);
    news = true;
    io_barrier();
}
#define HANDLER(name)                                                                                                  \
    void name(void);                                                                                                   \
    void name(void) {                                                                                                  \
        half_over();                                                                                                   \
    }
HANDLER(DMA1_Stream0_IRQHandler)
HANDLER(DMA1_Stream1_IRQHandler)
HANDLER(DMA1_Stream2_IRQHandler)
HANDLER(DMA1_Stream6_IRQHandler)
HANDLER(DMA2_Stream1_IRQHandler)
HANDLER(DMA2_Stream5_IRQHandler)

typedef struct {
    uint8_t (*next)(void *state);
    void *state;
    size_t left;                /* bytes that are not in the ring yet */
    uint32_t zero, one, period; /* steps of the timer */
    uint32_t divider, cycles;   /* of a step in clocks of the timer, and of a period in those of the core */
} train;

/* PSC, ARR and the compare values of the channels that are in use */
typedef struct {
    uint32_t psc, arr, ccr[4];
} setting;

/* `mhz` is what the timer counts. */
static bool plan(train *t, uint32_t mhz, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    if (period_ns < 800 || period_ns > 100000000 || zero_ns > period_ns || one_ns > period_ns)
        return false;
    uint32_t whole = (uint32_t)(((uint64_t)period_ns * mhz + 500) / 1000);
    uint32_t divider = (whole - 1) / 65535 + 1;
#define STEPS_OF(ns) ((uint32_t)(((uint64_t)(ns) * mhz + 500 * divider) / (1000 * divider)))
    t->zero = STEPS_OF(zero_ns);
    t->one = STEPS_OF(one_ns);
    t->period = STEPS_OF(period_ns);
    t->divider = divider;
    t->cycles = t->period * divider * (PER_US / mhz);
    return (t->zero || !zero_ns) && (t->one || !one_ns);
}

/* Fills one half: with the next bytes, and with periods without a pulse if there are none left. */
static void fill(train *t, uint32_t half) {
    uint32_t to = io_address(ring) + 4 * HALF * (half & 1);
    for (int i = 0; i < HALF / 8; i++) {
        uint32_t byte = 0, zero = 0, one = 0;
        if (t->left) {
            t->left--;
            byte = t->next(t->state);
            zero = t->zero, one = t->one;
        }
        for (uint32_t bit = 0x80; bit; bit >>= 1, to += 4)
            io_put(to, byte & bit ? one : zero);
    }
}

static uint32_t channels_on(uint32_t tim) {
    uint32_t ccer = io_get(TIM_CCER(tim)), found = 0;
    for (uint32_t i = 0; i < 4; i++)
        if (ccer >> 4 * i & 5) /* CCxE and CCxNE */
            found |= BIT(i);
    return found;
}

/* The timer goes by `to` from its next period on, and this returns once that has begun. Until then outputs
 * rest or finish what they do, so the core only sleeps through what is long. */
static void change(uint32_t tim, const setting *to, setting *old) {
    uint32_t channels = channels_on(tim);
    io_set(TIM_CR1(tim), TIM_ARPE | TIM_UDIS | TIM_URS);
    if (old) {
        old->psc = io_get(TIM_PSC(tim));
        old->arr = io_get(TIM_ARR(tim));
    }
    io_put(TIM_PSC(tim), to->psc);
    io_put(TIM_ARR(tim), to->arr);
    for (uint32_t i = 0; i < 4; i++) {
        if (!(channels & BIT(i)))
            continue;
        if (old)
            old->ccr[i] = io_get(TIM_CCR(tim, i + 1));
        io_put(TIM_CCR(tim, i + 1), to->ccr[i]);
    }
    io_put(TIM_SR(tim), ~TIM_UIF);
    io_clear(TIM_CR1(tim), TIM_UDIS);
    if (!(io_get(TIM_CR1(tim)) & TIM_CEN)) {
        io_put(TIM_EGR(tim), TIM_UG);
        io_set(TIM_CR1(tim), TIM_CEN);
        return;
    }
    for (uint32_t start = ticks(); !(io_get(TIM_SR(tim)) & TIM_UIF);)
        if (ticks() - start > 2 * PER_MS)
            hal_idle();
}

/* Lengths that the DMA has fetched */
static uint32_t fetched(void) {
    uint32_t over, at;
    do {
        over = halves;
        at = RING - io_get(DMA_NDTR);
    } while (over != halves);
    return over * HALF + (at - (over & 1) * HALF) % RING; /* also when the interrupt is about to come */
}

/* Halves 0 and 1 are in the ring, and the DMA runs. A length goes to the timer one period before its own, so
 * the last one is over when two more have been. */
static bool follow(train *t, uint32_t end) {
    for (uint32_t served = 0;;) {
        news = false;
        if (halves != served) {
            if (halves - served > 1)
                return false;
            fill(t, served++);
            if (halves != served) /* the DMA was here meanwhile */
                return false;
            continue;
        }
        uint32_t now = fetched();
        if (now >= end)
            return halves - served <= 1;
        if (end > (served + 1) * HALF)
            sleep_until(&news);
        else if ((uint64_t)(end - now) * t->cycles > 2 * PER_MS)
            hal_idle();
    }
}

int hal_pulses_from(hal_pwm out, uint8_t (*next)(void *state), void *state, size_t n, uint32_t zero_ns, uint32_t one_ns,
                    uint32_t period_ns) {
    train t = {.next = next, .state = state, .left = n};
    if (n >> 28 || out.timer >= sizeof routes / sizeof *routes || !routes[out.timer].unit ||
        !plan(&t, timer_hertz(out.timer) / 1000000, zero_ns, one_ns, period_ns))
        return HAL_ERANGE;
    uint32_t tim = timer_on(out.timer), shift = 8 * ((out.channel - 1) & 1);
    uint32_t enable = BIT(4 * (out.channel - 1) + (out.complementary ? 2 : 0));
    if (!(io_get(TIM_CCER(tim)) & enable)) { /* low at first, as nothing has been compared with yet */
        io_change(TIM_CCMR(tim, out.channel), 0xffu << shift, TIM_PWM1_PRELOADED << shift);
        io_set(TIM_CCER(tim), enable);
        timer_drives(out.timer);
        pin_signal(out.out, PUSH_PULL, NO_PULL);
    }
    if (!n)
        return HAL_OK;
    fill(&t, 0);
    fill(&t, 1);
    setting rest = {.psc = t.divider - 1, .arr = t.period - 1}, before = {0};
    change(tim, &rest, &before);

    now = routes[out.timer];
    io_set(RCC_AHB1ENR, BIT(20 + now.unit));
    io_get(RCC_AHB1ENR);
    io_put(DMA_IFCR, ALL_FLAGS << FLAGS_AT);
    io_put(DMA_NDTR, RING);
    io_put(DMA_PAR, TIM_CCR(tim, out.channel));
    io_put(DMA_M0AR, io_address(ring));
    halves = 0;
    irq_enable(now.irq, FIRST_BUSES);
    io_put(DMA_CR, RUNNING | (uint32_t)now.channel << 25);
    io_set(TIM_DIER(tim), UDE);
    bool in_time = follow(&t, 8 * n + 2);
    io_clear(TIM_DIER(tim), UDE);
    io_put(DMA_CR, 0);
    turns(DMA_CR, DMA_EN, 0, 10); /* RM 10.3.17: it finishes what it is at */
    io_put(DMA_IFCR, ALL_FLAGS << FLAGS_AT);

    /* If no output is on nobody needs the old period, and the next call would wait for its end. */
    if (!(before.ccr[0] | before.ccr[1] | before.ccr[2] | before.ccr[3]))
        before.psc = rest.psc, before.arr = rest.arr;
    change(tim, &before, NULL);
    return in_time ? HAL_OK : HAL_ELATE;
}

static uint8_t next_of(void *data) {
    const uint8_t **at = data;
    return *(*at)++;
}

int hal_pulses(hal_pwm out, const uint8_t *data, size_t n, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    return hal_pulses_from(out, next_of, &data, n, zero_ns, one_ns, period_ns);
}
