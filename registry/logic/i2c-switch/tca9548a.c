/* TI TCA9548A, after SCPS207H.
 *
 * Between SDA and SD0, SCL and SC0 .. lies a transistor whose gate is at the supply: it carries a
 * low level and lets each side rise to its own pull-up. Here it is a switch, closed while its
 * channel is chosen and one of its ends is low; `model` has `sd0` to `sd7` and `sc0` to `sc7`. */
#include "nh_model.h"

enum { CHANNELS = 8 };

static const struct wire {
    int up, down, element;
} wires[2 * CHANNELS] = {
    {PIN_SDA, PIN_SD0, ELEM_SD0_CLOSED}, {PIN_SCL, PIN_SC0, ELEM_SC0_CLOSED}, {PIN_SDA, PIN_SD1, ELEM_SD1_CLOSED},
    {PIN_SCL, PIN_SC1, ELEM_SC1_CLOSED}, {PIN_SDA, PIN_SD2, ELEM_SD2_CLOSED}, {PIN_SCL, PIN_SC2, ELEM_SC2_CLOSED},
    {PIN_SDA, PIN_SD3, ELEM_SD3_CLOSED}, {PIN_SCL, PIN_SC3, ELEM_SC3_CLOSED}, {PIN_SDA, PIN_SD4, ELEM_SD4_CLOSED},
    {PIN_SCL, PIN_SC4, ELEM_SC4_CLOSED}, {PIN_SDA, PIN_SD5, ELEM_SD5_CLOSED}, {PIN_SCL, PIN_SC5, ELEM_SC5_CLOSED},
    {PIN_SDA, PIN_SD6, ELEM_SD6_CLOSED}, {PIN_SCL, PIN_SC6, ELEM_SC6_CLOSED}, {PIN_SDA, PIN_SD7, ELEM_SD7_CLOSED},
    {PIN_SCL, PIN_SC7, ELEM_SC7_CLOSED},
};

typedef struct i2c_switch {
    uint8_t chosen, coming; /* a bit for each channel; what is written counts from the STOP on */
    uint16_t closed;
} i2c_switch;

static void connect(nh_part *p, i2c_switch *s) {
    for (int i = 0; i < 2 * CHANNELS; i++) {
        bool low = !nh_level(p, wires[i].up) || !nh_level(p, wires[i].down);
        bool closed = s->chosen >> i / 2 & 1 && low;
        if (closed != (s->closed >> i & 1))
            nh_tune(p, wires[i].element, closed);
        s->closed = (uint16_t)((s->closed & ~(1u << i)) | (unsigned)closed << i);
    }
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    if (nh_level(p, PIN_A0) || nh_level(p, PIN_A1) || nh_level(p, PIN_A2))
        nh_fault(p, "an address pin is high: this part is described with the address 0x70, all three low");
    nh_load(p, PIN_VCC, 0.2e-6);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    i2c_switch *s = state;
    if (pin == PIN_RESET && !high)
        s->chosen = s->coming = 0;
    connect(p, s);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)state, (void)port, (void)read;
    return nh_level(p, PIN_RESET);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)p, (void)port;
    ((i2c_switch *)state)->coming = byte;
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)p, (void)port;
    return ((i2c_switch *)state)->coming;
}

static void i2c_stop(nh_part *p, void *state, int port) {
    i2c_switch *s = state;
    (void)port;
    s->chosen = s->coming;
    connect(p, s);
}

const nh_model tca9548a = {
    .name = "tca9548a",
    .state_size = sizeof(i2c_switch),
    .power = power,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
