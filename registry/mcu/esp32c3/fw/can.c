/* can.c - hal_can.h with the TWAI controller (TRM chapter 31).
 *
 * Its one filter lets everything in, because the header promises several of them; the interrupt sorts. */
#include "hal_can.h"
#include "irq.h"

enum { QUEUE = 8, FILTERS = 16, BYTES = 13 };

/* As in the buffers of the controller, TRM tables 31.4-3 to 31.4-10 */
typedef struct {
    uint8_t bytes[BYTES];
} packed;

static packed received[HAL_CAN_BUFFER], waiting[QUEUE];
static volatile uint32_t head, tail; /* frames that have come in, and that have been fetched */
static uint32_t queued, sent;        /* frames that were given to the queue, and that have left it */
static volatile uint32_t lost, times_off;
static struct {
    uint32_t id, mask;
    bool extended;
} filters[FILTERS];
static volatile uint32_t filter_count;
static bool running; /* hal_can_init() has returned 0 once */

/* ----------------------------------------------------------------- frames */

static uint32_t id_of(const uint8_t *b) {
    if (b[0] & TWAI_FF)
        return (uint32_t)b[1] << 21 | (uint32_t)b[2] << 13 | (uint32_t)b[3] << 5 | b[4] >> 3;
    return (uint32_t)b[1] << 3 | b[2] >> 5;
}

static bool wanted(const uint8_t *b) {
    uint32_t id = id_of(b);
    for (uint32_t i = 0; i < filter_count; i++)
        if (filters[i].extended == ((b[0] & TWAI_FF) != 0) && !((id ^ filters[i].id) & filters[i].mask))
            return true;
    return false;
}

static void receive(void) {
    uint32_t status;
    while ((status = TWAI_STATUS) & TWAI_RX_BUF_ST) {
        packed f;
        if (!(status & TWAI_MISS_ST))
            for (int i = 0; i < BYTES; i++)
                f.bytes[i] = (uint8_t)TWAI_DATA(i);
        TWAI_CMD = TWAI_RELEASE_BUF;
        if (status & TWAI_MISS_ST) {
            lost++;
        } else if (wanted(f.bytes)) {
            if (head - tail == HAL_CAN_BUFFER) {
                lost++;
                continue;
            }
            received[head % HAL_CAN_BUFFER] = f;
            __asm__ volatile("" : : : "memory");
            head++;
        }
    }
    if (status & TWAI_OVERRUN_ST)
        TWAI_CMD = TWAI_CLR_OVERRUN;
}

/* Gives the next frame to the controller if that has sent the last one. */
static void send_next(void) {
    if (queued == sent || !(TWAI_STATUS & TWAI_TX_BUF_ST))
        return;
    const packed *f = &waiting[sent++ % QUEUE];
    for (int i = 0; i < BYTES; i++)
        TWAI_DATA(i) = f->bytes[i];
    TWAI_CMD = TWAI_TX_REQ;
}

static void on_can(void) {
    (void)TWAI_INT_RAW; /* clears it */
    if (TWAI_MODE & TWAI_RESET_MODE) {
        /* TRM 31.4.7.3: off after too many errors. The 128 times 11 bits begin with the end of that mode. */
        sent = queued;
        times_off++;
        TWAI_MODE = TWAI_RX_FILTER_MODE;
        return;
    }
    receive();
    send_next();
}

bool hal_can_get(hal_can bus, hal_can_frame *frame) {
    (void)bus;
    if (head == tail)
        return false;
    const uint8_t *b = received[tail % HAL_CAN_BUFFER].bytes, length = b[0] & 15;
    *frame = (hal_can_frame){.id = id_of(b), .extended = b[0] & TWAI_FF, .remote = b[0] & TWAI_RTR};
    frame->length = length > 8 ? 8 : length; /* TRM 31.4.4.4 */
    for (int i = 0; i < frame->length && !frame->remote; i++)
        frame->data[i] = b[(frame->extended ? 5 : 3) + i];
    __asm__ volatile("" : : : "memory");
    tail++;
    return true;
}

int hal_can_send(hal_can bus, const hal_can_frame *frame) {
    (void)bus;
    if (frame->fd || frame->fast || frame->length > 8 || frame->id >> (frame->extended ? 29 : 11))
        return HAL_ERANGE;
    if (!running)
        return HAL_EBUS;
    packed f = {{(uint8_t)((frame->extended ? TWAI_FF : 0) | (frame->remote ? TWAI_RTR : 0) | frame->length)}};
    uint32_t id = frame->id << (frame->extended ? 3 : 21);
    int n = 1;
    for (int shift = 24; shift >= (frame->extended ? 0 : 16); shift -= 8)
        f.bytes[n++] = (uint8_t)(id >> shift);
    for (int i = 0; i < frame->length && !frame->remote; i++)
        f.bytes[n++] = frame->data[i];

    int result = HAL_OK;
    uint32_t before = hal_irq_off();
    if (TWAI_STATUS & TWAI_BUS_OFF_ST) {
        result = HAL_EBUS;
    } else if (queued - sent == QUEUE) {
        result = HAL_EFULL;
    } else {
        waiting[queued++ % QUEUE] = f;
        send_next();
    }
    hal_irq_on(before);
    return result;
}

/* ----------------------------------------------------------------- set-up */

int hal_can_accept(hal_can bus, uint32_t id, uint32_t mask, bool extended) {
    (void)bus;
    if (!running)
        return HAL_EBUS;
    if (filter_count == FILTERS)
        return HAL_EFULL;
    uint32_t before = hal_irq_off();
    filters[filter_count].id = id;
    filters[filter_count].mask = mask & (extended ? 0x1fffffff : 0x7ff);
    filters[filter_count].extended = extended;
    filter_count++;
    hal_irq_on(before);
    return HAL_OK;
}

hal_can_health hal_can_status(hal_can bus) {
    (void)bus;
    if (!running)
        return (hal_can_health){.state = HAL_CAN_OFF};
    uint32_t before = hal_irq_off();
    bool off = TWAI_STATUS & TWAI_BUS_OFF_ST;
    uint32_t sending = TWAI_TX_ERR_CNT, receiving = TWAI_RX_ERR_CNT;
    hal_irq_on(before);
    if (off) /* the counter of the controller counts something else then */
        return (hal_can_health){.state = HAL_CAN_OFF, .send_errors = 256, .lost = lost, .times_off = times_off};
    return (hal_can_health){.state = sending > 127 || receiving > 127 ? HAL_CAN_PASSIVE : HAL_CAN_ACTIVE,
                            .send_errors = (uint16_t)sending,
                            .receive_errors = (uint16_t)receiving,
                            .lost = lost,
                            .times_off = times_off};
}

int hal_can_init(hal_can bus, uint32_t bit_rate, uint32_t data_rate) {
    /* TRM 31.4.2: a quantum is 25 ns times the prescaler, a bit has 1 + 16 + 8 of them at most. The more
     * there are, the closer the reading comes to 80 %. */
    enum { QUANTA_HERTZ = 40000000, PRESCALERS = 8192 };
    if (!bit_rate || bit_rate > 1000000 || data_rate)
        return HAL_ERANGE;
    uint32_t quanta = 25, prescaler = 0;
    for (; quanta >= 8; quanta--) {
        prescaler = (QUANTA_HERTZ / quanta + bit_rate / 2) / bit_rate;
        int64_t off = (int64_t)bit_rate * quanta * prescaler - QUANTA_HERTZ;
        if (prescaler && prescaler <= PRESCALERS && (off < 0 ? -off : off) * 1000 <= QUANTA_HERTZ)
            break;
    }
    if (quanta < 8)
        return HAL_ERANGE;
    uint32_t after = (quanta + 2) / 5, jump = after < 4 ? after : 4;

    CPU_INT_ENABLE &= ~BIT(IRQ_CAN);
    head = tail = queued = sent = lost = times_off = filter_count = 0;
    hal_unit_on(PERIP_TWAI);
    TWAI_MODE = TWAI_RESET_MODE | TWAI_RX_FILTER_MODE;
    TWAI_BUS_TIMING_0 = (jump - 1) << 14 | (prescaler - 1);
    TWAI_BUS_TIMING_1 = (after - 1) << 4 | (quanta - 2 - after);
    TWAI_CLOCK_DIVIDER = TWAI_CLOCK_OFF;
    for (int i = 4; i < 8; i++)
        TWAI_DATA(i) = 0xff; /* the mask: whatever comes */
    TWAI_INT_ENA = TWAI_RX_INT | TWAI_TX_INT | TWAI_ERR_WARN_INT | TWAI_OVERRUN_INT;
    hal_pin_output(bus.tx, SIGNAL_TWAI);
    hal_pin_input(bus.rx, SIGNAL_TWAI);
    hal_irq(IRQ_CAN, SOURCE_TWAI, on_can);
    TWAI_MODE = TWAI_RX_FILTER_MODE;
    running = true;
    return HAL_OK;
}
