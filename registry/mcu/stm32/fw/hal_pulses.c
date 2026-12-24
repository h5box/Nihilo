/* hal_pulses.c - hal_pulses() and hal_pulses_from() of hal.h.
 *
 * Whenever a period of the timer ends, it takes over the length of the next pulse and asks the DMA
 * for the one after it (RM 29.4.8 and 29.5.16), so there is a whole period to fetch that. The lengths
 * lie in a ring; main() fills the half that the DMA has left. */
#include "stm32.h"

/* The last channel of the second controller, which nothing else here uses: channel 11 of the multiplexer
 * on the G431 and 13 on the G474 (RM 13.3.2). The STM32G031 has one controller with five. */
#ifdef STM32G031
#define DMA 0x40020000u
#define CHANNEL 5
#define DMA_CLOCK BIT(0) /* of DMAMUX1 as well */
#else
#define DMA 0x40020400u
#define CHANNEL 6
#define DMA_CLOCK (BIT(1) | BIT(2)) /* DMA2 and DMAMUX1 */
#endif
#define DMA_ISR (DMA + 0x00)
#define DMA_IFCR (DMA + 0x04)
#define FLAGS_AT (4 * (CHANNEL - 1))
#define DONE BIT(1)
#define HALF_DONE BIT(2)
#define DMA_CCR (DMA + 0x08 + 0x14 * (CHANNEL - 1))
#define DMA_CNDTR (DMA_CCR + 0x04)
#define DMA_CPAR (DMA_CCR + 0x08)
#define DMA_CMAR (DMA_CCR + 0x0c)
/* EN, TCIE, HTIE, DIR, CIRC, MINC, and the highest priority. The registers of some timers have 32 bits,
 * and a bus would write 16 to both halves of them (RM 2.1.6), so those are widened. */
#define RUNNING (BIT(0) | BIT(1) | BIT(2) | BIT(4) | BIT(5) | BIT(7) | 2u << 8 | 1u << 10 | 3u << 12)
#ifdef STM32G031
#define DMAMUX_CCR (0x40020800u + 4 * 4)
#elif defined STM32G474
#define DMAMUX_CCR (0x40020800u + 4 * 13)
#else
#define DMAMUX_CCR (0x40020800u + 4 * 11)
#endif
#ifdef STM32G031
enum { IRQ_DMA = 11 };
#define DMA_IRQHandler DMA1_Ch4_5_DMAMUX1_OVR_IRQHandler
#else
enum { IRQ_DMA = 97 };
#define DMA_IRQHandler DMA2_Channel6_IRQHandler
#endif
#define UDE BIT(8) /* in TIMx_DIER */

/* TIMx_UP, RM table 93 and RM0444 table 55 */
static const uint8_t requests[] = {
#ifdef STM32G031
    [HAL_TIM1] = 25, [HAL_TIM2] = 31, [HAL_TIM3] = 37, [HAL_TIM16] = 46, [HAL_TIM17] = 49,
#else
    [HAL_TIM1] = 46, [HAL_TIM8] = 53,  [HAL_TIM2] = 60,  [HAL_TIM3] = 65,
    [HAL_TIM4] = 71, [HAL_TIM15] = 79, [HAL_TIM16] = 83, [HAL_TIM17] = 85,
#ifdef STM32G474
    [HAL_TIM5] = 76, [HAL_TIM20] = 90,
#endif
#endif
};

enum { RING = 256, HALF = RING / 2 };
static uint16_t ring[RING];

/* Halves that the DMA has been through. Its two flags come in turns: one of them alone means one half, and
 * both mean two at least, which is too late however many they are. */
static volatile uint32_t halves;
static volatile bool news;

void DMA_IRQHandler(void);
void DMA_IRQHandler(void) {
    uint32_t flags = io_get(DMA_ISR) >> FLAGS_AT & (DONE | HALF_DONE);
    io_put(DMA_IFCR, flags << FLAGS_AT);
    halves += (flags & DONE ? 1 : 0) + (flags & HALF_DONE ? 1 : 0);
    news = true;
}

typedef struct {
    uint8_t (*next)(void *state);
    void *state;
    size_t left;                /* bytes that are not in the ring yet */
    uint32_t zero, one, period; /* steps of the timer */
    uint32_t divider, cycles;   /* of a step, and of a period */
} train;

/* PSC, ARR and the compare values of the channels that are in use */
typedef struct {
    uint32_t psc, arr, ccr[4];
} setting;

static bool plan(train *t, uint32_t zero_ns, uint32_t one_ns, uint32_t period_ns) {
    if (period_ns < 800 || period_ns > 100000000 || zero_ns > period_ns || one_ns > period_ns)
        return false;
    uint32_t whole = (uint32_t)(((uint64_t)period_ns * PER_US + 500) / 1000);
    uint32_t divider = (whole - 1) / 65535 + 1;
#define STEPS_OF(ns) ((uint32_t)(((uint64_t)(ns) * PER_US + 500 * divider) / (1000 * divider)))
    t->zero = STEPS_OF(zero_ns);
    t->one = STEPS_OF(one_ns);
    t->period = STEPS_OF(period_ns);
    t->divider = divider;
    t->cycles = t->period * divider;
    return (t->zero || !zero_ns) && (t->one || !one_ns);
}

/* Fills one half: with the next bytes, and with periods without a pulse if there are none left. */
static void fill(train *t, uint32_t half) {
    uint32_t to = io_address(ring) + 2 * HALF * (half & 1);
    for (int i = 0; i < HALF / 8; i++) {
        uint32_t byte = 0, zero = 0, one = 0;
        if (t->left) {
            t->left--;
            byte = t->next(t->state);
            zero = t->zero, one = t->one;
        }
        for (uint32_t bit = 0x80; bit; bit >>= 1, to += 2)
            io_put16(to, byte & bit ? one : zero);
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
        at = RING - io_get(DMA_CNDTR);
    } while (over != halves);
    return over * HALF + (at - (over & 1) * HALF) % RING; /* also when the interrupt is about to come */
}

/* Halves 0 and 1 are in the ring, and the DMA runs. A length is fetched one period before its own, so the
 * last one is over when two more have been. */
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
    if (n >> 28 || !plan(&t, zero_ns, one_ns, period_ns))
        return HAL_ERANGE;
    uint32_t tim = timer_on(out.timer), shift = 8 * ((out.channel - 1) & 1);
    uint32_t enable = BIT(4 * (out.channel - 1) + (out.complementary ? 2 : 0));
    if (!(io_get(TIM_CCER(tim)) & enable)) { /* low at first, as nothing has been compared with yet */
        io_change(TIM_CCMR(tim, out.channel), 0x100ffu << shift, TIM_PWM1_PRELOADED << shift);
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

    io_set(RCC_AHB1ENR, DMA_CLOCK);
    io_get(RCC_AHB1ENR);
    io_put(DMAMUX_CCR, requests[out.timer]);
    io_put(DMA_IFCR, 15u << FLAGS_AT);
    io_put(DMA_CNDTR, RING);
    io_put(DMA_CPAR, TIM_CCR(tim, out.channel));
    io_put(DMA_CMAR, io_address(ring));
    halves = 0;
    irq_enable(IRQ_DMA, FIRST_BUSES);
    io_put(DMA_CCR, RUNNING);
    io_set(TIM_DIER(tim), UDE);
    bool in_time = follow(&t, 8 * n + 2);
    io_clear(TIM_DIER(tim), UDE);
    io_put(DMA_CCR, 0);
    io_put(DMA_IFCR, 15u << FLAGS_AT);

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
