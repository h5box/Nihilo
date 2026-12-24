/* A serial terminal on a USB adapter: 8N1, one byte at a time in each direction.
 * It is powered by its own computer, so it is there before the device is. */
#include "nh_model.h"

#include <math.h>

enum { START_BIT = 0, STOP_BIT = 9, QUEUE_SIZE = 4096 };

typedef struct adapter {
    bool plugged;

    /* Receiver: waits for a falling edge, then looks at the middle of every bit. */
    bool receiving;
    uint8_t rx_bit; /* to be looked at next */
    uint8_t rx_byte;
    uint32_t rx_errors;
    nh_time rx_start;
    nh_time rx_edge;     /* the last one, of either direction */
    nh_time rx_shortest; /* between two of the last ones */
    uint32_t rx_edges;   /* how many those are */
    uint32_t rx_alike;   /* and how often they were as close together as that */
    nh_time rx_length;   /* of one bit, when that was seen often enough; else 0 */

    /* Sender. */
    bool sending;
    uint8_t tx_bit; /* on the wire now */
    uint16_t first, waiting;
    nh_time tx_start;
    uint8_t queue[QUEUE_SIZE];
} adapter;

/* USB adapters stop somewhere below 12 Mbaud. */
static bool baud_is_possible(nh_part *p) {
    double baud = nh_param(p, PARAM_BAUD);
    return baud >= 50 && baud <= 12e6;
}

/* `bits` bit times after `start`. Always counted from the start bit, so that
 * rounding does not add up. */
static nh_time bits_after(nh_part *p, nh_time start, double bits) {
    return start + (nh_time)(bits * (double)NH_S / nh_param(p, PARAM_BAUD));
}

static void plan(nh_part *p, const adapter *t) {
    nh_time rx = t->receiving ? bits_after(p, t->rx_start, t->rx_bit + 0.5) : NH_NEVER;
    nh_time tx = t->sending ? bits_after(p, t->tx_start, t->tx_bit + 1.0) : NH_NEVER;
    nh_wake_at(p, rx < tx ? rx : tx);
}

/* True for the 1st, 2nd, 4th, 8th .. time: shows that it goes on without
 * filling the log. */
static bool worth_a_note(uint32_t count) {
    return (count & (count - 1)) == 0;
}

/* The usual rate that is nearest to bits of this length, or 0 if none is near. */
static double usual_rate(double baud) {
    static const double RATES[] = {300,    1200,   2400,   4800,   9600,   14400,  19200,   38400, 57600,
                                   115200, 230400, 250000, 460800, 500000, 921600, 1000000, 2e6,   3e6};
    for (unsigned i = 0; i < sizeof RATES / sizeof RATES[0]; i++)
        if (fabs(baud / RATES[i] - 1) < 0.04)
            return RATES[i];
    return 0;
}

/* Text has single bits in nearly every byte, so the shortest time between two edges is
 * the length of one bit; once may be a spike. Says so if that is another one than here. */
static bool other_speed(nh_part *p, const adapter *t) {
    if (t->rx_length == 0)
        return false;
    double baud = (double)NH_S / (double)t->rx_length, own = nh_param(p, PARAM_BAUD), usual = usual_rate(baud);
    if (fabs(baud / own - 1) < 0.04)
        return false;
    nh_note(p, "framing error %u: the device sends %.0f baud%s, this terminal listens at %.0f", (unsigned)t->rx_errors,
            usual > 0 ? usual : baud, usual > 0 ? "" : ", which is no usual rate", own);
    return true;
}

static void framing_error(nh_part *p, adapter *t) {
    t->rx_errors++;
    if (!worth_a_note(t->rx_errors) || other_speed(p, t))
        return;
    if (t->rx_byte == 0)
        nh_note(p, "framing error %u: the line stays low, a break, a sender without power or a much slower one",
                (unsigned)t->rx_errors);
    else
        nh_note(p, "framing error %u: no stop bit after 0x%02x at %.0f baud", (unsigned)t->rx_errors, t->rx_byte,
                nh_param(p, PARAM_BAUD));
}

static void look_at_bit(nh_part *p, adapter *t) {
    bool high = nh_level(p, PIN_RX);
    if (t->rx_bit == START_BIT) {
        t->receiving = !high; /* else it was only a spike */
        t->rx_byte = 0;
    } else if (t->rx_bit < STOP_BIT) {
        t->rx_byte |= (uint8_t)(high << (t->rx_bit - 1));
    } else {
        t->receiving = false;
        if (high)
            nh_console(p, t->rx_byte);
        else
            framing_error(p, t);
    }
    t->rx_bit++;
}

static void put_bit(nh_part *p, const adapter *t) {
    bool high = t->tx_bit == STOP_BIT || (t->tx_bit != START_BIT && t->queue[t->first] >> (t->tx_bit - 1) & 1);
    nh_drive(p, PIN_TX, high ? NH_HIGH : NH_LOW);
}

static void send_next(nh_part *p, adapter *t) {
    t->sending = t->waiting > 0;
    t->tx_bit = START_BIT;
    t->tx_start = nh_now(p);
    if (t->sending)
        put_bit(p, t);
}

static void bit_sent(nh_part *p, adapter *t) {
    if (t->tx_bit < STOP_BIT) {
        t->tx_bit++;
        put_bit(p, t);
        return;
    }
    t->first = (t->first + 1) % QUEUE_SIZE;
    t->waiting--;
    send_next(p, t);
}

static void set_plugged(nh_part *p, adapter *t, bool plugged) {
    t->plugged = plugged;
    t->receiving = t->sending = false;
    t->waiting = 0;
    nh_drive(p, PIN_TX, plugged ? NH_HIGH : NH_Z);
    plan(p, t);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    if (!baud_is_possible(p))
        nh_fault(p, "no terminal runs at %g baud", nh_param(p, PARAM_BAUD));
    set_plugged(p, state, baud_is_possible(p) && nh_stimulus(p, STIM_CONNECTED) >= 0.5);
}

static void wake(nh_part *p, void *state) {
    adapter *t = state;
    nh_time now = nh_now(p);
    if (t->receiving && bits_after(p, t->rx_start, t->rx_bit + 0.5) <= now)
        look_at_bit(p, t);
    if (t->sending && bits_after(p, t->tx_start, t->tx_bit + 1.0) <= now)
        bit_sent(p, t);
    plan(p, t);
}

static void measure(nh_part *p, adapter *t) {
    nh_time length = nh_now(p) - t->rx_edge;
    t->rx_edge = nh_now(p);
    if (t->rx_edges++ % 64 == 0) { /* anew, or a spike would count for ever */
        t->rx_shortest = NH_NEVER;
        t->rx_alike = 0;
    } else if ((double)length < 0.9 * (double)t->rx_shortest) {
        t->rx_shortest = length;
        t->rx_alike = 1;
    } else if ((double)length < 1.1 * (double)t->rx_shortest) {
        t->rx_alike++;
    }
    if (t->rx_alike >= 4)
        t->rx_length = t->rx_shortest;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    adapter *t = state;
    if (pin == PIN_RX)
        measure(p, t);
    if (pin != PIN_RX || high || !t->plugged || t->receiving)
        return;
    t->receiving = true;
    t->rx_bit = START_BIT;
    t->rx_start = nh_now(p);
    plan(p, t);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    adapter *t = state;
    bool plugged = value >= 0.5 && baud_is_possible(p);
    if (index == STIM_CONNECTED && plugged != t->plugged)
        set_plugged(p, t, plugged);
}

static void console(nh_part *p, void *state, uint8_t byte) {
    adapter *t = state;
    if (!t->plugged) {
        nh_note(p, "0x%02x typed into a terminal that is not plugged in", byte);
        return;
    }
    if (t->waiting == QUEUE_SIZE) {
        nh_fault(p, "more than %d bytes typed ahead: 0x%02x is lost", QUEUE_SIZE, byte);
        return;
    }
    t->queue[(t->first + t->waiting) % QUEUE_SIZE] = byte;
    t->waiting++;
    if (!t->sending)
        send_next(p, t);
    plan(p, t);
}

const nh_model terminal = {
    .name = "terminal",
    .state_size = sizeof(adapter),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .console = console,
};
