/* hal_can.c - hal_can.h with CAN1 of an AT32M41x (RM chapter 22). RM is the reference manual, V2.02.
 *
 * Its filters can only be written while it is reset, and with that all frames are lost that wait. So it lets every
 * frame in, and the interrupt looks whether somebody wants it. */
#include "hal_can.h"
#include "board.h"
#include <stm32.h>

#define CAN 0x40006400u
#define ACTIME (CAN + 0x04)
#define FDTIME (CAN + 0x08)
#define LBTCFG (CAN + 0x10)
#define FOREVER (7u << 28 | 7u << 24) /* it tries again without a limit */
#define STS (CAN + 0x14)
#define EIF BIT(1)
#define ROIF BIT(6)
#define RIF BIT(7)
#define EPASS BIT(30)
#define CTRLSTAT (CAN + 0x28)
#define BUSOFF BIT(0)
#define RESET BIT(7)
#define TSA BIT(8)
#define TSALL BIT(9)
#define TSNEXT BIT(22)
#define WAITING(status) ((status) >> 16 & 7) /* frames to be sent, and 4 more if there is no room */
#define RSTAT(status) ((status) >> 24 & 3)
#define RREL BIT(28)
/* What CTRLSTAT holds while it runs: the way of ISO 11898-1 and the other bit that a reset sets, frames go into the
 * three secondary buffers, which leave in their order, and when there is no room new frames are lost and not old ones.
 * It is never read to be written back: BUSOFF would clear the counters of errors. */
#define RUNS (BIT(23) | BIT(20) | BIT(15) | BIT(30))
#define ERR (CAN + 0x2c)
#define RBUF (CAN + 0x70)
#define TBUF (CAN + 0xcc)
#define DATA 16 /* bytes from the beginning of a buffer */
#define IDE BIT(16)
#define FDF BIT(17)
#define BRS BIT(18)
#define RMF BIT(20)
#define INTEN (CAN + 0x140)

enum { IRQ_RX = 20, IRQ_ERR = 22, FILTERS = 16 };

static struct {
    hal_can_frame ring[HAL_CAN_BUFFER];
    volatile uint32_t head, tail; /* frames that have come in, and that have been fetched */
    volatile uint32_t lost, times_off;
    struct {
        uint32_t id, mask;
        bool extended;
    } filter[FILTERS];
    volatile uint32_t filters; /* in use */
    bool off;
    bool two_rates;
    bool running; /* hal_can_init() has returned 0 once */
} state;

static const uint8_t lengths[16] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64};

/* ----------------------------------------------------------------- frames */

static bool wanted(uint32_t id, bool extended) {
    for (uint32_t i = 0; i < state.filters; i++)
        if (state.filter[i].extended == extended && !((state.filter[i].id ^ id) & state.filter[i].mask))
            return true;
    return false;
}

static void take(void) {
    uint32_t id = io_get(RBUF), format = io_get(RBUF + 4);
    bool extended = format & IDE;
    id = extended ? id & 0x1fffffff : id >> 18 & 0x7ff; /* RM 22.3.4 */
    if (!wanted(id, extended))
        return;
    if (state.head - state.tail == HAL_CAN_BUFFER) {
        state.lost++;
        return;
    }
    hal_can_frame *to = &state.ring[state.head % HAL_CAN_BUFFER];
    *to = (hal_can_frame){
        .id = id, .extended = extended, .remote = format & RMF, .fd = format & FDF, .fast = format & BRS};
    to->length = lengths[format & 15];
    if (!to->fd && to->length > 8)
        to->length = 8;
    for (uint32_t i = 0; !to->remote && i < to->length; i += 4) {
        uint32_t word = io_get(RBUF + DATA + i);
        for (uint32_t k = i; k < i + 4 && k < to->length; k++, word >>= 8)
            to->data[k] = (uint8_t)word;
    }
    state.head++;
}

void CAN1_RX_IRQHandler(void);
void CAN1_RX_IRQHandler(void) {
    uint32_t flags = io_get(STS) & (ROIF | RIF);
    io_put(STS, flags);
    state.lost += !!(flags & ROIF); /* one at least */
    while (RSTAT(io_get(CTRLSTAT))) {
        take();
        io_put(CTRLSTAT, RUNS | RREL);
    }
}

/* It has gone off the bus: what waits is dropped. The 128 times 11 bits run already (RM 22.3.8). */
void CAN1_ERR_IRQHandler(void);
void CAN1_ERR_IRQHandler(void) {
    io_put(STS, EIF);
    bool off = io_get(CTRLSTAT) & BUSOFF;
    if (off && !state.off) {
        state.times_off++;
        io_put(CTRLSTAT, RUNS | TSA);
    }
    state.off = off;
}

bool hal_can_get(hal_can bus, hal_can_frame *frame) {
    (void)bus;
    if (state.head == state.tail)
        return false;
    *frame = state.ring[state.tail % HAL_CAN_BUFFER];
    state.tail++;
    return true;
}

int hal_can_send(hal_can bus, const hal_can_frame *frame) {
    (void)bus;
    uint32_t code = 0;
    while (code < 15 && lengths[code] < frame->length)
        code++;
    if (lengths[code] != frame->length || frame->id >> (frame->extended ? 29 : 11) || (!frame->fd && code > 8) ||
        (frame->fd ? !state.two_rates || frame->remote : frame->fast))
        return HAL_ERANGE;
    if (!state.running)
        return HAL_EBUS;
    uint32_t status = io_get(CTRLSTAT);
    if (status & BUSOFF)
        return HAL_EBUS;
    if (WAITING(status) & 4)
        return HAL_EFULL;
    io_put(TBUF, frame->extended ? frame->id : frame->id << 18);
    io_put(TBUF + 4, code | (frame->extended ? IDE : 0) | (frame->fd ? FDF : 0) | (frame->fast ? BRS : 0) |
                         (frame->remote ? RMF : 0));
    io_put(TBUF + 8, 0);
    for (uint32_t i = 0; !frame->remote && i < frame->length; i += 4) {
        uint32_t word = 0;
        for (uint32_t k = 0; k < 4 && i + k < frame->length; k++)
            word |= (uint32_t)frame->data[i + k] << 8 * k;
        io_put(TBUF + DATA + i, word);
    }
    /* The bus may have been lost meanwhile. */
    uint32_t old = irqs_off();
    bool on = !(io_get(CTRLSTAT) & BUSOFF);
    if (on)
        io_put(CTRLSTAT, RUNS | TSNEXT | TSALL);
    irqs_back(old);
    return on ? HAL_OK : HAL_EBUS;
}

/* ----------------------------------------------------------------- set-up */

int hal_can_accept(hal_can bus, uint32_t id, uint32_t mask, bool extended) {
    (void)bus;
    if (!state.running)
        return HAL_EBUS;
    if (state.filters == FILTERS)
        return HAL_EFULL;
    uint32_t i = state.filters;
    state.filter[i].id = id;
    state.filter[i].mask = mask & (extended ? 0x1fffffff : 0x7ff);
    state.filter[i].extended = extended;
    io_barrier();
    state.filters = i + 1; /* from now on it counts */
    return HAL_OK;
}

hal_can_health hal_can_status(hal_can bus) {
    (void)bus;
    if (!state.running)
        return (hal_can_health){.state = HAL_CAN_OFF};
    uint32_t counts = io_get(ERR);
    if (io_get(CTRLSTAT) & BUSOFF) /* the counter has only 8 bits */
        return (hal_can_health){
            .state = HAL_CAN_OFF, .send_errors = 256, .lost = state.lost, .times_off = state.times_off};
    return (hal_can_health){.state = io_get(STS) & EPASS ? HAL_CAN_PASSIVE : HAL_CAN_ACTIVE,
                            .send_errors = (uint16_t)(counts >> 24),
                            .receive_errors = (uint16_t)(counts >> 16 & 0xff),
                            .lost = state.lost,
                            .times_off = state.times_off};
}

#if BOARD_CHIP_HSE_HERTZ
/* A bit of so many quanta, which are `prescaler` cycles long; false if that is not the rate to 0.1 %. */
static bool divide(uint32_t rate, uint32_t prescaler, uint32_t longest, uint32_t *before, uint32_t *after) {
    uint32_t quanta = (HERTZ / prescaler + rate / 2) / rate;
    int64_t off = (int64_t)rate * quanta * prescaler - HERTZ;
    *after = (quanta + 2) / 5;
    *before = quanta - *after;
    return quanta >= 5 && (off < 0 ? -off : off) * 1000 <= HERTZ && *before <= longest && *after <= 128;
}
#endif

int hal_can_init(hal_can bus, uint32_t bit_rate, uint32_t data_rate) {
#ifdef AT32M416
    const uint32_t fastest = 8000000;
#else
    const uint32_t fastest = 0; /* without FD */
#endif
#if !BOARD_CHIP_HSE_HERTZ
    (void)fastest;
    (void)bus;
    (void)bit_rate;
    (void)data_rate;
    return HAL_ERANGE; /* the internal oscillator is up to 2 % off, DS table 30 */
#else
    if (!bit_rate || bit_rate > 1000000 || data_rate > fastest || (data_rate && data_rate < bit_rate))
        return HAL_ERANGE;
    /* The shortest quantum that makes both rates, for they share it. RM 22.7.2 to 22.7.4: before the sampling point
     * there are 2 to 513 of them, among the fast ones 257, of which as many as SSPOFF can hold are used. */
    uint32_t k = 1, before, after, fast_before = 5, fast_after = 3;
    while (!divide(bit_rate, k, 513, &before, &after) ||
           (data_rate && !divide(data_rate, k, 254, &fast_before, &fast_after)))
        if (++k > 32)
            return HAL_ERANGE;
    io_change(CRM_PICLKS, 3u << 24, 1u << 24); /* the PLL, whose frequency is HERTZ */
    clocks_on(RCC_APB1ENR, BIT(25));
    io_put(INTEN, 0);
    io_put(CTRLSTAT, RUNS | RESET);
    if (!turns(CTRLSTAT, RESET, RESET, 1000))
        return HAL_EBUS;
    io_put(ACTIME, (after - 1) << 24 | (after - 1) << 16 | (before - 2));
    io_put(FDTIME, (fast_after - 1) << 24 | (fast_after - 1) << 16 | (fast_before - 2));
    /* RM 22.6.4: while it sends fast, its bits come back later than they are read. ISO 11898-1 allows this only with
     * a prescaler of 1 or 2. */
    io_put(LBTCFG, FOREVER | (data_rate && k <= 2 ? fast_before + 1 : 0) << 8 | (k - 1));
    io_put(STS, 0x3fff);
    state.head = state.tail = state.lost = state.times_off = state.filters = 0;
    state.off = false;
    state.two_rates = data_rate;
    io_put(INTEN, EIF | ROIF | RIF); /* in the order of STS */
    irq_enable(IRQ_RX, FIRST_BUSES);
    irq_enable(IRQ_ERR, FIRST_BUSES);
    pin_signal(bus.tx, PUSH_PULL, NO_PULL);
    pin_signal(bus.rx, PUSH_PULL, PULL_UP);
    io_put(CTRLSTAT, RUNS);
    if (!turns(CTRLSTAT, RESET, 0, 1000))
        return HAL_EBUS;
    state.running = true;
    return HAL_OK;
#endif
}
