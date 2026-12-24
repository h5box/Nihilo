/* Reads both converters, in steps, and tries what their drivers do not use. */
#include "board.h"
#include "hal.h"
/* The boards in wrong/ have one of the converters only. */
#ifdef BOARD_CS_SCLK
#include "cs1237_drv.h"
#endif
#ifdef BOARD_NAU7802_ADDRESS
#include "nau7802_drv.h"
#endif

#ifdef BOARD_HX_SCK
#include "bridge_adc_drv.h"
#endif

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void tell(const char *name, int error, int32_t value) {
    char text[16];
    int at = sizeof text;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    say(name);
    if (error < 0) {
        say(" ERR\n");
        return;
    }
    text[--at] = 0;
    text[--at] = '\n';
    text[--at] = ' ';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    say(" ");
    say(text + at);
}

#if defined BOARD_CS_SCLK && defined BOARD_NAU7802_ADDRESS
enum { MANY = 40 };

/* Does the spread of forty values lie within a third of `usual`? */
static void judge(const char *name, const int32_t *seen, int32_t usual) {
    int32_t mean = 0;
    uint32_t squares = 0;
    for (int i = 0; i < MANY; i++)
        mean += seen[i];
    mean /= MANY;
    for (int i = 0; i < MANY; i++) {
        int32_t d = (seen[i] - mean) * 16 / usual;
        squares += (uint32_t)(d * d);
    }
    squares /= MANY - 1;
    say(name);
    /* 256 times 0.67 and 1.33 squared */
    say(squares > 114 && squares < 455 ? " spreads as promised\n" : " spreads otherwise\n");
}
#endif

#ifdef BOARD_NAU7802_ADDRESS
static int32_t nau(int *error) {
    int32_t value = 0;
    int got = 0;
    while (!*error && !got) {
        got = nau7802_read(BOARD_BUS, BOARD_NAU7802_ADDRESS, &value);
        if (got < 0)
            *error = got;
    }
    return value;
}

static void nau_set(uint8_t reg, uint8_t value, int *error) {
    const uint8_t out[2] = {reg, value};
    if (!*error)
        *error = hal_i2c_write(BOARD_BUS, BOARD_NAU7802_ADDRESS, out, 2);
}
#endif

#ifdef BOARD_CS_SCLK
static cs1237 cell;

static int32_t cs(int *error) {
    int32_t value = 0;
    while (!cs1237_ready(&cell))
        ;
    if (!*error)
        *error = cs1237_read(&cell, &value);
    return value;
}
#endif

#ifdef BOARD_HX_SCK
static bridge_adc hx;

static void weigh(const char *name, bridge_adc_input next) {
    int32_t value = 0;
    while (!bridge_adc_ready(&hx))
        ;
    int e = bridge_adc_read(&hx, next, &value);
    tell(name, e, value);
}
#endif

int main(void) {
    int e = 0;
    int32_t value;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
#ifdef BOARD_HX_SCK
    bridge_adc_init(&hx, BOARD_HX_SCK, BOARD_HX_DOUT);
#endif
#ifdef BOARD_CS_SCLK
    cs1237_init(&cell, BOARD_CS_SCLK, BOARD_CS_DOUT);
#endif
#ifdef BOARD_NAU7802_ADDRESS
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    e = nau7802_start(BOARD_BUS, BOARD_NAU7802_ADDRESS, NAU7802_4V5, NAU7802_80_SPS);
    value = nau(&e);
    tell("NAU7802", e, value);
#endif
#ifdef BOARD_CS_SCLK
    e = 0;
    value = cs(&e);
    tell("CS1237", e, value);
#endif
#if defined BOARD_CS_SCLK && defined BOARD_NAU7802_ADDRESS
    /* the second input, which wants no offset taken away, and then the temperature */
    static int32_t seen[MANY];
    nau_set(0x02, 0xb0, &e);
    value = nau(&e);
    tell("other way", e, value);
    nau_set(0x02, 0x30, &e);
    nau_set(0x01, 0x00, &e);
    nau_set(0x11, 0x02, &e);
    value = nau(&e);
    tell("warm", e, value / 1000);

    e = cs1237_set(&cell, CS1237_40_SPS, CS1237_X64);
    value = cs(&e);
    tell("half", e, value);
    hal_pin_write(BOARD_CS_SCLK, true);
    hal_sleep_ms(5);
    hal_pin_write(BOARD_CS_SCLK, false);
    hal_sleep_ms(1);
    value = cs(&e);
    tell("awake", e, value);
    weigh("HX711", BRIDGE_B_32);
    weigh("B 32", BRIDGE_A_64);
    weigh("A 64", BRIDGE_A_128);
    bridge_adc_sleep(&hx);
    hal_sleep_ms(1);
    bridge_adc_wake(&hx);
    weigh("rested", BRIDGE_A_128);
    bridge_adc_sleep(&hx);

    nau_set(0x11, 0x00, &e);
    nau_set(0x01, 0x07, &e);
    for (int i = 0; i < MANY; i++)
        seen[i] = nau(&e);
    /* 19.73 bits of the range from end to end, and the root of eight for 80 a second */
    judge("NAU7802", seen, 54);
    if (!e)
        e = cs1237_set(&cell, CS1237_640_SPS, CS1237_X128);
    for (int i = 0; i < MANY; i++)
        seen[i] = cs(&e);
    /* 180 nV from peak to peak are 27.3 nV, and eight times that with 640 a second */
    judge("CS1237", seen, 94);
    if (e)
        say("ERR\n");
#endif
#if defined BOARD_HX_SCK && !defined BOARD_CS_SCLK
    weigh("HX711", BRIDGE_A_128);
#endif
    for (;;)
        hal_sleep_ms(1000);
}
