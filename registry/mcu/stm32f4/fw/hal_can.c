/* hal_can.c - hal_can.h with CAN1 and CAN2 (RM chapter 32, bxCAN). */
#include "hal_can.h"
#include "board.h"
#include "stm32.h"

#define CAN1 0x40006400u
#define MCR(can) ((can) + 0x00)
#define INRQ BIT(0)
#define TXFP BIT(2) /* frames leave in the order in which they came */
#define ABOM BIT(6) /* comes back by itself */
#define MSR(can) ((can) + 0x04)
#define INAK BIT(0)
#define ERRI BIT(2)
#define TSR(can) ((can) + 0x08)
#define ABORT_ALL (BIT(7) | BIT(15) | BIT(23))
#define RF0R(can) ((can) + 0x0c)
#define FULL0 BIT(3)
#define FOVR0 BIT(4)
#define RFOM0 BIT(5)
#define IER(can) ((can) + 0x14)
#define FMPIE0 BIT(1)
#define BOFIE BIT(10)
#define ERRIE BIT(15)
#define ESR(can) ((can) + 0x18)
#define EPVF BIT(1)
#define BOFF BIT(2)
#define BTR(can) ((can) + 0x1c)
#define SEND(can, box) ((can) + 0x180 + 16 * (box))
#define TXRQ BIT(0)
#define RTR BIT(1)
#define IDE BIT(2)
#define RECEIVED(can) ((can) + 0x1b0)
/* The filters belong to CAN1 and serve both. */
#define FMR (CAN1 + 0x200)
#define FINIT BIT(0)
#define FS1R (CAN1 + 0x20c)
#define FA1R (CAN1 + 0x21c)
#define FILTER(i) (CAN1 + 0x240 + 8 * (i))
enum { FILTERS = 14 }; /* of each */

static const struct {
    uint32_t base;
    uint8_t bit, irq_receive, irq_errors;
} units[HAL_CAN_BUSES] = {
    [HAL_CAN1] = {CAN1, 25, 20, 22},
    [HAL_CAN2] = {0x40006800, 26, 64, 66},
};

static struct {
    hal_can_frame ring[HAL_CAN_BUFFER];
    volatile uint32_t head, tail; /* frames that have come in, and that have been fetched */
    volatile uint32_t lost, times_off;
    uint32_t filters; /* in use */
    bool running;     /* hal_can_init() has returned 0 once */
} state[HAL_CAN_BUSES];

/* ----------------------------------------------------------------- frames */

static void take(uint32_t at, hal_can_frame *to) {
    uint32_t first = io_get(at);
    *to = (hal_can_frame){.extended = first & IDE, .remote = first & RTR};
    to->id = to->extended ? first >> 3 : first >> 21;
    uint32_t length = io_get(at + 4) & 15;
    to->length = (uint8_t)(length > 8 ? 8 : length);
    if (to->remote)
        return;
    for (uint32_t i = 0; i < to->length; i += 4) {
        uint32_t word = io_get(at + 8 + i);
        for (uint32_t k = i; k < i + 4 && k < to->length; k++, word >>= 8)
            to->data[k] = (uint8_t)word;
    }
}

static void receive(int unit) {
    uint32_t can = units[unit].base, status;
    while ((status = io_get(RF0R(can))) & 3) {
        if (status & FOVR0) { /* one at least */
            io_put(RF0R(can), FOVR0);
            state[unit].lost++;
        }
        if (state[unit].head - state[unit].tail < HAL_CAN_BUFFER) {
            take(RECEIVED(can), &state[unit].ring[state[unit].head % HAL_CAN_BUFFER]);
            state[unit].head++;
        } else {
            state[unit].lost++;
        }
        io_put(RF0R(can), RFOM0);
        while (io_get(RF0R(can)) & RFOM0) {
        }
    }
}

/* It has gone off the bus: what waits is dropped. With ABOM the 128 times 11 bits run already. */
static void trouble(int unit) {
    uint32_t can = units[unit].base;
    if (io_get(ESR(can)) & BOFF) {
        state[unit].times_off++;
        io_put(TSR(can), ABORT_ALL);
    }
    io_put(MSR(can), ERRI);
}

#define HANDLER(name, function, unit)                                                                                  \
    void name##_IRQHandler(void);                                                                                      \
    void name##_IRQHandler(void) {                                                                                     \
        function(unit);                                                                                                \
    }
HANDLER(CAN1_RX0, receive, HAL_CAN1)
HANDLER(CAN1_SCE, trouble, HAL_CAN1)
HANDLER(CAN2_RX0, receive, HAL_CAN2)
HANDLER(CAN2_SCE, trouble, HAL_CAN2)

bool hal_can_get(hal_can bus, hal_can_frame *frame) {
    if (state[bus.unit].head == state[bus.unit].tail)
        return false;
    *frame = state[bus.unit].ring[state[bus.unit].tail % HAL_CAN_BUFFER];
    state[bus.unit].tail++;
    return true;
}

int hal_can_send(hal_can bus, const hal_can_frame *frame) {
    uint32_t can = units[bus.unit].base;
    if (frame->length > 8 || frame->id >> (frame->extended ? 29 : 11) || frame->fd || frame->fast)
        return HAL_ERANGE;
    if (!state[bus.unit].running || io_get(ESR(can)) & BOFF)
        return HAL_EBUS;
    uint32_t box = 0;
    while (!(io_get(TSR(can)) & BIT(26 + box))) /* TME */
        if (++box == 3)
            return HAL_EFULL;
    uint32_t to = SEND(can, box), words[2] = {0};
    for (uint32_t i = 0; !frame->remote && i < frame->length; i++)
        words[i / 4] |= (uint32_t)frame->data[i] << 8 * (i % 4);
    io_put(to + 4, frame->length);
    io_put(to + 8, words[0]);
    io_put(to + 12, words[1]);
    /* The bus may have been lost meanwhile. */
    uint32_t old = irqs_off();
    bool on = !(io_get(ESR(can)) & BOFF);
    if (on)
        io_put(to, (frame->extended ? frame->id << 3 | IDE : frame->id << 21) | (frame->remote ? RTR : 0) | TXRQ);
    irqs_back(old);
    return on ? HAL_OK : HAL_EBUS;
}

/* ----------------------------------------------------------------- set-up */

int hal_can_accept(hal_can bus, uint32_t id, uint32_t mask, bool extended) {
    if (!state[bus.unit].running)
        return HAL_EBUS;
    if (state[bus.unit].filters == FILTERS)
        return HAL_EFULL;
    /* RM figure 342, one filter of 32 bits: which kind it is always counts, whether it is remote never does. */
    uint32_t i = (bus.unit == HAL_CAN2 ? FILTERS : 0) + state[bus.unit].filters++;
    io_put(FILTER(i), extended ? id << 3 | IDE : id << 21);
    io_put(FILTER(i) + 4, (extended ? mask << 3 : mask << 21) | IDE);
    io_set(FA1R, BIT(i)); /* from now on it counts */
    return HAL_OK;
}

hal_can_health hal_can_status(hal_can bus) {
    if (!state[bus.unit].running)
        return (hal_can_health){.state = HAL_CAN_OFF};
    uint32_t esr = io_get(ESR(units[bus.unit].base)), lost = state[bus.unit].lost,
             times_off = state[bus.unit].times_off;
    if (esr & BOFF)
        return (hal_can_health){.state = HAL_CAN_OFF, .send_errors = 256, .lost = lost, .times_off = times_off};
    return (hal_can_health){.state = esr & EPVF ? HAL_CAN_PASSIVE : HAL_CAN_ACTIVE,
                            .send_errors = (uint16_t)(esr >> 16 & 0xff),
                            .receive_errors = (uint16_t)(esr >> 24),
                            .lost = lost,
                            .times_off = times_off};
}

#if BOARD_CHIP_HSE_HERTZ
/* The value of BTR for the shortest quantum that makes the rate to 0.1 %; 0 if there is none. Before the
 * sampling point there are 1 + 1 to 16 quanta, behind it 1 to 8 (RM 32.7.7). */
static uint32_t timing(uint32_t rate) {
    for (uint32_t k = 1; rate && k <= 1024; k++) {
        uint32_t quanta = (APB1_HERTZ / k + rate / 2) / rate, after = (quanta + 2) / 5, before = quanta - after;
        if (quanta < 5)
            break;
        int64_t off = (int64_t)rate * quanta * k - APB1_HERTZ;
        if ((off < 0 ? -off : off) * 1000 <= APB1_HERTZ && before <= 17 && after <= 8)
            return ((after < 4 ? after : 4) - 1) << 24 | (after - 1) << 20 | (before - 2) << 16 | (k - 1);
    }
    return 0;
}
#endif

int hal_can_init(hal_can bus, uint32_t bit_rate, uint32_t data_rate) {
#if !BOARD_CHIP_HSE_HERTZ
    (void)bus;
    (void)bit_rate;
    (void)data_rate;
    return HAL_ERANGE; /* the internal oscillator is up to 4 % off, DS table 34 */
#else
    uint32_t can = units[bus.unit].base, btr = bit_rate > 1000000 || data_rate ? 0 : timing(bit_rate);
    if (!btr)
        return HAL_ERANGE;
    bool first = !(io_get(RCC_APB1ENR) & BIT(25));
    clocks_on(RCC_APB1ENR, BIT(25) | BIT(units[bus.unit].bit));
    if (first) { /* all filters have 32 bits and a mask, and lead to the first FIFO */
        io_put(FMR, FILTERS << 8 | FINIT);
        io_put(FS1R, 0x0fffffff);
        io_put(FMR, FILTERS << 8);
    }
    io_put(IER(can), 0);
    io_put(MCR(can), INRQ | TXFP | ABOM); /* and no longer SLEEP */
    if (!turns(MSR(can), INAK, INAK, 1000))
        return HAL_EBUS;
    io_put(TSR(can), ABORT_ALL);
    io_put(BTR(can), btr);
    io_clear(FA1R, (BIT(FILTERS) - 1) << (bus.unit == HAL_CAN2 ? FILTERS : 0));
    while (io_get(RF0R(can)) & 3) /* what an earlier life has left */
        io_put(RF0R(can), RFOM0);
    io_put(RF0R(can), FULL0 | FOVR0);
    io_put(MSR(can), ERRI);
    state[bus.unit].head = state[bus.unit].tail = state[bus.unit].lost = state[bus.unit].filters = 0;
    state[bus.unit].times_off = 0;
    io_put(IER(can), FMPIE0 | BOFIE | ERRIE);
    irq_enable(units[bus.unit].irq_receive, FIRST_BUSES);
    irq_enable(units[bus.unit].irq_errors, FIRST_BUSES);
    pin_signal(bus.tx, PUSH_PULL, NO_PULL);
    pin_signal(bus.rx, PUSH_PULL, PULL_UP);
    io_put(MCR(can), TXFP | ABOM);
    state[bus.unit].running = true;
    return HAL_OK;
#endif
}
