/* TSC2046 after TI's SBAS265G, revised January 2008.
 *
 * Its switches to the foils are elements, so that where the finger is and how hard it presses comes out of the
 * circuit. A conversion looks at its pins with the last bit of the control byte, 3 clocks after the
 * switches have closed. If whole words come from a controller, all bits of a word come at once: then it sees the
 * foils as they were before, and only a second conversion of the same kind with PD0 set in the first is right.
 *
 * Left out: control bytes that do not begin where a byte of the wire begins, with which 15 clocks for
 * a conversion are possible; the noise; the droop of the inputs; the 20 uA before the first control byte. */
#define SPI_SCK PIN_DCLK
#define SPI_MOSI PIN_DIN
#define SPI_MISO PIN_DOUT
#include "model/spi/spi.h"

#include <math.h>

/* How often it looks for a finger. The real one needs no clock for that. */
#define EACH (500 * NH_US)
#define CONVERTING 280e-6 /* A */
#define REFERENCE 500e-6
#define DOWN 0.5e-6 /* A, estimate: the sheet says 3 uA at the most */
#define PEN 0.35    /* of VCC */

enum { START = 0x80, EIGHT = 0x08, SINGLE = 0x04, REF_ON = 0x02, ADC_ON = 0x01 };
enum { TEMP0, READ_Y, VBAT, READ_Z1, READ_Z2, READ_X, AUX, TEMP1 };

typedef struct touch {
    spi_wire wire;
    uint8_t control; /* the last one */
    uint8_t phase;   /* 1 while the first byte of a result goes out, 2 during the second */
    uint16_t result; /* 16 bits as they go out */
    bool acquiring, asked;
} touch;

static bool of_foil(int channel) {
    return channel == READ_X || channel == READ_Y || channel == READ_Z1 || channel == READ_Z2;
}

/* The switches for a channel, or for the rest between two. */
static void close_switches(nh_part *p, const touch *c, int channel) {
    bool wait = channel < 0;
    bool pen = wait && c->asked && !(c->control & ADC_ON);
    nh_tune(p, ELEM_XP_CLOSED, channel == READ_X);
    nh_tune(p, ELEM_YP_CLOSED, channel == READ_Y || channel == READ_Z1 || channel == READ_Z2);
    nh_tune(p, ELEM_XN_CLOSED, channel == READ_X || channel == READ_Z1 || channel == READ_Z2);
    nh_tune(p, ELEM_YN_CLOSED, channel == READ_Y || pen);
    nh_tune(p, ELEM_PEN_CLOSED, pen);
    nh_tune(p, ELEM_BATTERY_CLOSED, channel == VBAT);
    if (!wait)
        nh_drive(p, PIN_PENIRQ, of_foil(channel) ? NH_LOW : NH_HIGH);
    else if (!pen)
        nh_drive(p, PIN_PENIRQ, NH_HIGH);
}
static void show_pen(nh_part *p) {
    nh_drive(p, PIN_PENIRQ, nh_volts(p, PIN_XP) < PEN * nh_volts(p, PIN_VCC) ? NH_LOW : NH_HIGH);
}
static void draw(nh_part *p, const touch *c, bool converts) {
    nh_load(p, PIN_VCC, (converts ? CONVERTING : DOWN) + (c->control & REF_ON ? REFERENCE : 0));
}

static double diode(nh_part *p, bool more) {
    double t = nh_stimulus(p, STIM_TEMPERATURE);
    return 0.6 - 2.1e-3 * (t - 25) + (more ? (t + 273.15) * 1e-3 / 2.573 : 0);
}
static uint16_t convert(nh_part *p, uint8_t control) {
    int channel = control >> 4 & 7, pin = PIN_VCC;
    double in = 0, low = 0, high = nh_volts(p, PIN_VREF);
    double xp = nh_volts(p, PIN_XP), yp = nh_volts(p, PIN_YP), xn = nh_volts(p, PIN_XN), yn = nh_volts(p, PIN_YN);
    switch (channel) {
    case READ_Y:
    case READ_Z1:
        in = xp;
        pin = PIN_XP;
        break;
    case READ_X:
        in = yp;
        pin = PIN_YP;
        break;
    case READ_Z2:
        in = yn;
        pin = PIN_YN;
        break;
    case VBAT:
        in = nh_volts(p, PIN_VBAT) / 4;
        pin = PIN_VBAT;
        break;
    case AUX:
        in = nh_volts(p, PIN_AUX);
        pin = PIN_AUX;
        break;
    default:
        in = diode(p, channel == TEMP1);
        break;
    }
    if (!(control & SINGLE)) {
        if (of_foil(channel)) {
            high = channel == READ_X ? xp : yp;
            low = channel == READ_Y ? yn : xn;
        } else {
            nh_fault(p, "channel %d without SER/DFR: only the foils can be measured against themselves", channel);
        }
    } else if (high < 0.95) {
        nh_fault(p, "converts with a reference of %.2f V; it needs 1 V or more", high);
    }
    double steps = floor((in - low) / fmax(high - low, 1e-3) * 4096 + nh_stimulus(p, STIM_OFFSET));
    return (uint16_t)nh_converted(p, pin, steps < 0 ? 0 : steps > 4095 ? 4095 : (uint32_t)steps, 4095);
}

static void acquire(nh_part *p, touch *c, uint8_t control) {
    c->acquiring = true;
    close_switches(p, c, control >> 4 & 7);
}
/* The converter is done, or CS has stopped it. */
static void rest(nh_part *p, touch *c) {
    c->acquiring = false;
    c->phase = 0;
    close_switches(p, c, -1);
    draw(p, c, c->wire.selected && c->control & ADC_ON);
}

static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    touch *c = state;
    if (!bits) {
        nh_drive(p, PIN_BUSY, NH_LOW);
        return 0;
    }
    if (c->phase == 1) {
        c->phase = 2;
        /* Between two conversions with PD0 the switches stay. */
        if (!(c->control & ADC_ON)) {
            rest(p, c);
            c->phase = 2;
        }
        return c->result & 0xff;
    }
    c->phase = 0;
    if (!(in & START))
        return 0;
    if (!c->acquiring)
        acquire(p, c, (uint8_t)in);
    c->control = (uint8_t)in;
    c->asked = true;
    c->acquiring = false;
    c->phase = 1;
    /* One clock for BUSY, then the bits, then zeros. */
    c->result = (uint16_t)(convert(p, c->control) << 3);
    if (c->control & EIGHT)
        c->result &= 0x7f80;
    nh_tune(p, ELEM_REFERENCE_CLOSED, (c->control & REF_ON) != 0);
    draw(p, c, true);
    /* 25 pF have been charged: nothing holds the switches in single-ended mode. */
    if (c->control & SINGLE && !(c->control & ADC_ON))
        close_switches(p, c, c->control >> 4 & 7);
    return c->result >> 8;
}
static void spi_over(nh_part *p, void *state, bool whole) {
    touch *c = state;
    (void)whole;
    nh_drive(p, PIN_BUSY, NH_Z);
    rest(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    touch *c = state;
    spi_edge(p, state, &c->wire, pin, high);
    if (pin != PIN_DCLK || !c->wire.selected)
        return;
    /* With the fifth bit it knows the channel. */
    if (high && c->wire.got == 5 && c->phase != 1 && c->wire.in & 0x10 && !c->acquiring)
        acquire(p, c, (uint8_t)(c->wire.in << 3));
    /* BUSY for one clock after a control byte. */
    if (!high && c->phase == 1 && c->wire.got < 2)
        nh_drive(p, PIN_BUSY, c->wire.got == 0 ? NH_HIGH : NH_LOW);
}
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    touch *c = state;
    return spi_asked(p, state, &c->wire, port, in, bits);
}

static void look(nh_part *p) {
    nh_tune(p, ELEM_INNER_VOLTS, fmin(fmax(nh_stimulus(p, STIM_INNER), 0), 5));
}
static void power(nh_part *p, void *state, bool on) {
    touch *c = state;
    if (!on)
        return;
    look(p);
    draw(p, c, false);
    nh_drive(p, PIN_PENIRQ, NH_HIGH);
    nh_wake_at(p, nh_now(p) + EACH);
}
static void wake(nh_part *p, void *state) {
    touch *c = state;
    if (c->asked && !(c->control & ADC_ON) && c->phase != 1 && !c->acquiring)
        show_pen(p);
    nh_wake_at(p, nh_now(p) + EACH);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    (void)value;
    look(p);
}

const nh_model tsc2046_model = {
    .name = "tsc2046",
    .state_size = sizeof(touch),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .stimulus = stimulus,
};
