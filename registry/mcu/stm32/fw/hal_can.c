/* hal_can.c - hal_can.h with FDCAN1 (RM chapter 44). */
#include "hal_can.h"
#include "board.h"
#include "stm32.h"

#define CAN 0x40006400u
#define DBTP (CAN + 0x0c)
#define TDC BIT(23)
#define CCCR (CAN + 0x18)
#define INIT BIT(0)
#define CCE BIT(1)
#define FDOE BIT(8)
#define BRSE BIT(9)
#define NBTP (CAN + 0x1c)
#define ECR (CAN + 0x40)
#define PSR (CAN + 0x44)
#define EP BIT(5)
#define BO BIT(7)
#define TDCR (CAN + 0x48)
#define IR (CAN + 0x50)
#define RF0N BIT(0)
#define RF0L BIT(2)
#define IR_BO BIT(19)
#define IE (CAN + 0x54)
#define ILE (CAN + 0x5c)
#define RXGFC (CAN + 0x80)
#define REJECT_OTHERS (2u << 2 | 2u << 4)
#define RXF0S (CAN + 0x90)
#define RXF0A (CAN + 0x94)
#define TXFQS (CAN + 0xc4)
#define TFQF BIT(21)
#define TXBAR (CAN + 0xcc)
#define CKDIV (CAN + 0x100)

/* The message RAM, figure 670 and tables 411 to 420 */
#define RAM 0x4000a400u
#define STANDARD_FILTER(i) (RAM + 4 * (i))
#define EXTENDED_FILTER(i) (RAM + 0x70 + 8 * (i))
#define RECEIVED(i) (RAM + 0xb0 + 72 * (i))
#define TRANSMIT(i) (RAM + 0x278 + 72 * (i))
#define RAM_END (RAM + 0x350)
enum { STANDARD_FILTERS = 28, EXTENDED_FILTERS = 8 };
#define XTD BIT(30)
#define RTR BIT(29)
#define FDF BIT(21)
#define BRS BIT(20)

enum { IRQ_FDCAN1_IT0 = 21 };

static hal_can_frame ring[HAL_CAN_BUFFER];
static volatile uint32_t head, tail; /* frames that have come in, and that have been fetched */
static volatile uint32_t lost;
static uint8_t standard, extended; /* filters in use */
static bool two_rates;

static const uint8_t lengths[16] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64};

/* ------------------------------------------------------------------ rates */

typedef struct {
    uint32_t prescaler, before, after; /* quanta around the sampling point; the first one is extra */
} timing;

/* The shortest quantum that makes the rate to 0.1 % */
static bool divide(uint32_t rate, uint32_t prescalers, uint32_t before, uint32_t after, timing *t) {
    if (!rate)
        return false;
    for (uint32_t k = 1; k <= prescalers; k++) {
        uint32_t quanta = (HERTZ / k + rate / 2) / rate;
        if (quanta < 5)
            return false;
        int64_t off = (int64_t)rate * quanta * k - HERTZ;
        if ((off < 0 ? -off : off) * 1000 > HERTZ)
            continue;
        *t = (timing){.prescaler = k, .after = (quanta + 2) / 5};
        t->before = quanta - 1 - t->after;
        if (t->before <= before && t->after <= after)
            return true;
    }
    return false;
}

/* ----------------------------------------------------------------- frames */

static void take(uint32_t at, hal_can_frame *to) {
    uint32_t first = io_get(at), second = io_get(at + 4);
    *to = (hal_can_frame){.extended = first & XTD, .remote = first & RTR, .fd = second & FDF, .fast = second & BRS};
    to->id = to->extended ? first & 0x1fffffff : first >> 18 & 0x7ff;
    to->length = lengths[second >> 16 & 15];
    if (!to->fd && to->length > 8)
        to->length = 8;
    if (to->remote)
        return;
    for (uint32_t i = 0; i < to->length; i += 4) {
        uint32_t word = io_get(at + 8 + i);
        for (uint32_t k = i; k < i + 4 && k < to->length; k++, word >>= 8)
            to->data[k] = (uint8_t)word;
    }
}

static void receive(void) {
    uint32_t status;
    while ((status = io_get(RXF0S)) & 15) {
        uint32_t at = status >> 8 & 3;
        if (head - tail < HAL_CAN_BUFFER) {
            take(RECEIVED(at), &ring[head % HAL_CAN_BUFFER]);
            head++;
        } else {
            lost++;
        }
        io_put(RXF0A, at);
    }
}

void FDCAN1_IT0_IRQHandler(void);
void FDCAN1_IT0_IRQHandler(void) {
    uint32_t flags = io_get(IR);
    io_put(IR, flags);
    if (flags & RF0L)
        lost++;
    receive();
    if ((flags & IR_BO) && (io_get(CCCR) & INIT)) {
        /* RM 44.4.13: off. CCE empties the queue; with INIT = 0 the 129 times 11 bits begin. */
        io_set(CCCR, CCE);
        io_clear(CCCR, INIT | CCE);
    }
}

bool hal_can_get(hal_can bus, hal_can_frame *frame) {
    (void)bus;
    if (tail == head)
        return false;
    *frame = ring[tail % HAL_CAN_BUFFER];
    tail++;
    return true;
}

int hal_can_send(hal_can bus, const hal_can_frame *frame) {
    (void)bus;
    uint32_t code = 0;
    while (code < 15 && lengths[code] < frame->length)
        code++;
    if (lengths[code] != frame->length || frame->id >> (frame->extended ? 29 : 11) || (!frame->fd && code > 8) ||
        (frame->fd ? !two_rates || frame->remote : frame->fast))
        return HAL_ERANGE;
    if (io_get(PSR) & BO)
        return HAL_EBUS;
    uint32_t status = io_get(TXFQS);
    if (status & TFQF)
        return HAL_EFULL;
    uint32_t index = status >> 16 & 3, to = TRANSMIT(index);
    io_put(to, (frame->extended ? XTD | frame->id : frame->id << 18) | (frame->remote ? RTR : 0));
    io_put(to + 4, code << 16 | (frame->fd ? FDF : 0) | (frame->fast ? BRS : 0));
    for (uint32_t i = 0; !frame->remote && i < frame->length; i += 4) {
        uint32_t word = 0;
        for (uint32_t k = 0; k < 4 && i + k < frame->length; k++)
            word |= (uint32_t)frame->data[i + k] << 8 * k;
        io_put(to + 8 + i, word);
    }
    /* If the bus was lost meanwhile the queue has been emptied, and begins elsewhere. */
    uint32_t old = irqs_off();
    bool same = !(io_get(PSR) & BO) && (io_get(TXFQS) >> 16 & 3) == index;
    if (same)
        io_put(TXBAR, BIT(index));
    irqs_back(old);
    return same ? HAL_OK : HAL_EBUS;
}

/* ------------------------------------------------------------- set-up */

int hal_can_accept(hal_can bus, uint32_t id, uint32_t mask, bool is_extended) {
    (void)bus;
    if (is_extended) {
        if (extended == EXTENDED_FILTERS)
            return HAL_EFULL;
        uint32_t at = EXTENDED_FILTER(extended++);
        io_put(at + 4, 2u << 30 | (mask & 0x1fffffff));
        io_put(at, 1u << 29 | (id & 0x1fffffff)); /* from now on it counts */
    } else {
        if (standard == STANDARD_FILTERS)
            return HAL_EFULL;
        io_put(STANDARD_FILTER(standard++), 2u << 30 | 1u << 27 | (id & 0x7ff) << 16 | (mask & 0x7ff));
    }
    return HAL_OK;
}

hal_can_health hal_can_status(hal_can bus) {
    (void)bus;
    uint32_t psr = io_get(PSR), ecr = io_get(ECR), receive_errors = ecr >> 8 & 0x7f;
    if (psr & BO)
        return (hal_can_health){.state = HAL_CAN_OFF, .send_errors = 256, .lost = lost};
    if (ecr & BIT(15))
        receive_errors = 128;
    return (hal_can_health){.state = psr & EP ? HAL_CAN_PASSIVE : HAL_CAN_ACTIVE,
                            .send_errors = (uint16_t)(ecr & 0xff),
                            .receive_errors = (uint16_t)receive_errors,
                            .lost = lost};
}

int hal_can_init(hal_can bus, uint32_t bit_rate, uint32_t data_rate) {
#ifndef BOARD_CHIP_HSE_HERTZ
    (void)divide;
    (void)bus;
    (void)bit_rate;
    (void)data_rate;
    return HAL_ERANGE; /* the internal oscillator is up to 1 % off, DS table 42 */
#else
    timing slow, fast = {.prescaler = 1, .before = 4, .after = 1};
    /* RM 44.4.7 and 44.4.3 */
    if (!divide(bit_rate, 512, 256, 128, &slow) ||
        (data_rate && (data_rate < bit_rate || !divide(data_rate, 32, 32, 16, &fast))))
        return HAL_ERANGE;
    io_change(RCC_CCIPR, 3u << 24, 2u << 24); /* PCLK1 */
    io_set(RCC_APB1ENR1, BIT(25));
    io_get(RCC_APB1ENR1);
    io_set(CCCR, INIT);
    if (!turns(CCCR, INIT, INIT, 1000))
        return HAL_EBUS;
    io_put(IE, 0);
    io_set(CCCR, CCE);
    two_rates = data_rate;
    io_put(CCCR, INIT | CCE | (two_rates ? FDOE | BRSE : 0));
    io_put(CKDIV, 0);
    io_put(NBTP, (slow.after - 1) << 25 | (slow.prescaler - 1) << 16 | (slow.before - 1) << 8 | (slow.after - 1));
    /* While it sends fast, bits come back through the transceiver later than they are read, so they are
     * read later too: as far behind their edge as others do it. Behind long quanta the delay of
     * a transceiver, up to 0.25 us, is shorter than the way to the sampling point, and the M_CAN
     * allows this only with a prescaler of 1 or 2. */
    bool compensate = two_rates && fast.prescaler <= 2;
    io_put(DBTP, (compensate ? TDC : 0) | (fast.prescaler - 1) << 16 | (fast.before - 1) << 8 | (fast.after - 1) << 4 |
                     (fast.after - 1));
    io_put(TDCR, (fast.prescaler * (1 + fast.before)) << 8);
    /* All filters are in the list from the start, switched off, for the list itself can only be changed
     * while the chip is off the bus. The RAM holds anything after power-up. */
    for (uint32_t at = RAM; at < RAM_END; at += 4)
        io_put(at, 0);
    for (uint32_t i = 0; i < STANDARD_FILTERS; i++)
        io_put(STANDARD_FILTER(i), 3u << 30);
    io_put(RXGFC, (uint32_t)EXTENDED_FILTERS << 24 | STANDARD_FILTERS << 16 | REJECT_OTHERS);
    standard = extended = 0;
    head = tail = lost = 0;
    io_put(IR, ~0u);
    io_put(IE, RF0N | RF0L | IR_BO);
    io_put(ILE, 1);
    irq_enable(IRQ_FDCAN1_IT0, FIRST_BUSES);
    pin_signal(bus.tx, PUSH_PULL, NO_PULL);
    pin_signal(bus.rx, PUSH_PULL, PULL_UP);
    io_clear(CCCR, INIT | CCE);
    return HAL_OK;
#endif
}
