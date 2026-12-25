/* Prints what the magnetometers tell, in nT, and tries what their drivers do not use. */
#include "board.h"
#include "hal.h"
/* The boards in wrong/ have some of the sensors only. */
#ifdef BOARD_LIS2MDL_ADDRESS
#include "lis2mdl_drv.h"
#endif
#ifdef BOARD_MMC5603_ADDRESS
#include "mmc5603_drv.h"
#endif
#ifdef BOARD_TMAG5273_ADDRESS
#include "tmag5273_drv.h"
#endif

typedef int (*reader)(hal_i2c bus, uint8_t address, field_sample *out);

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void number(int32_t value) {
    char text[16];
    int at = sizeof text;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[--at] = 0;
    text[--at] = ' ';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    say(text + at);
}

static void tell(const char *name, int error, const field_sample *s) {
    say(name);
    if (error) {
        say("ERR\n");
        return;
    }
    for (int i = 0; i < 3; i++)
        number(s->nanotesla[i]);
    say("\n");
}

static void first(const char *name, int error, reader read, uint8_t address) {
    field_sample s;
    if (!error)
        error = read(BOARD_BUS, address, &s);
    tell(name, error, &s);
}

#if defined BOARD_LIS2MDL_ADDRESS && defined BOARD_MMC5603_ADDRESS && defined BOARD_TMAG5273_ADDRESS
static void set(uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    if (hal_i2c_write(BOARD_BUS, address, out, 2))
        say("ERR\n");
}

static void get(uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    if (hal_i2c_write_read(BOARD_BUS, address, &reg, 1, in, n))
        say("ERR\n");
}

static void extras(void) {
    uint8_t lis[2], mmc[9], tmag[3];
    field_sample s;
    set(BOARD_MMC5603_ADDRESS, 0x1b, 0x02);
    /* temperature as well; angle between x and y; a pulse for each conversion */
    set(BOARD_TMAG5273_ADDRESS, 0x07, 0x01);
    set(BOARD_TMAG5273_ADDRESS, 0x03, 0x07);
    set(BOARD_TMAG5273_ADDRESS, 0x08, 0xa4);
    hal_sleep_ms(8);
    get(BOARD_LIS2MDL_ADDRESS, 0x6e | 0x80, lis, 2);
    get(BOARD_MMC5603_ADDRESS, 0x09, mmc, 1);
    get(BOARD_TMAG5273_ADDRESS, 0x10, tmag, 2);
    say("warm ");
    number((int16_t)(lis[1] << 8 | lis[0]));
    number(mmc[0]);
    number(tmag[0] << 8 | tmag[1]);
    get(BOARD_TMAG5273_ADDRESS, 0x19, tmag, 3);
    say("angle ");
    number(tmag[0] << 8 | tmag[1]);
    number(tmag[2]);

    set(BOARD_MMC5603_ADDRESS, 0x1b, 0x10);
    hal_sleep_ms(1);
    set(BOARD_MMC5603_ADDRESS, 0x1b, 0x01);
    hal_sleep_ms(8);
    get(BOARD_MMC5603_ADDRESS, 0x00, mmc, 9);
    for (int i = 0; i < 3; i++) {
        int32_t count = (int32_t)((uint32_t)mmc[2 * i] << 12 | (uint32_t)mmc[2 * i + 1] << 4 | mmc[6 + i] >> 4);
        s.nanotesla[i] = (count - 524288) * 3125 / 512;
    }
    tell("turned ", 0, &s);
    set(BOARD_LIS2MDL_ADDRESS, 0x62, 0x11);
}

/* Does the spread of forty values along x lie within a third of `usual`? */
static void judge(const char *name, reader read, uint8_t address, int32_t usual, uint32_t pause) {
    enum { MANY = 40 };
    int32_t seen[MANY], mean = 0;
    uint32_t squares = 0;
    field_sample s;
    say(name);
    for (int i = 0; i < MANY; i++) {
        if (read(BOARD_BUS, address, &s))
            say("ERR ");
        seen[i] = s.nanotesla[0];
        mean += seen[i] / MANY;
        hal_sleep_ms(pause);
    }
    for (int i = 0; i < MANY; i++) {
        int32_t d = (seen[i] - mean) * 16 / usual;
        squares += (uint32_t)(d * d);
    }
    squares /= MANY - 1;
    /* 256 times 0.67 and 1.33 squared */
    say(squares > 114 && squares < 455 ? " spreads as promised\n" : " spreads otherwise\n");
}

/* It converts all the time, and does not hold its results while they are read: near zero the bytes of two
 * conversions, 0x00 and 0xff, would make a field of 0.6 mT. */
static void whole(void) {
    int torn = 0;
    field_sample s;
    for (int i = 0; i < 300; i++) {
        if (tmag5273_read(BOARD_BUS, BOARD_TMAG5273_ADDRESS, &s))
            say("ERR ");
        for (int k = 0; k < 3; k++)
            torn += s.nanotesla[k] > 300000 || s.nanotesla[k] < -300000;
    }
    say(torn ? "TMAG5273 is torn\n" : "TMAG5273 is whole\n");
}
#endif

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
#ifdef BOARD_LIS2MDL_ADDRESS
    first("LIS2MDL ", lis2mdl_start(BOARD_BUS, BOARD_LIS2MDL_ADDRESS), lis2mdl_read, BOARD_LIS2MDL_ADDRESS);
#endif
#ifdef BOARD_MMC5603_ADDRESS
    first("MMC5603 ", mmc5603_start(BOARD_BUS, BOARD_MMC5603_ADDRESS), mmc5603_read, BOARD_MMC5603_ADDRESS);
#endif
#ifdef BOARD_TMAG5273_ADDRESS
    first("TMAG5273 ", tmag5273_start(BOARD_BUS, BOARD_TMAG5273_ADDRESS), tmag5273_read, BOARD_TMAG5273_ADDRESS);
#endif
#if defined BOARD_LIS2MDL_ADDRESS && defined BOARD_MMC5603_ADDRESS && defined BOARD_TMAG5273_ADDRESS
    extras();
    judge("LIS2MDL", lis2mdl_read, BOARD_LIS2MDL_ADDRESS, 300, 8);
    judge("MMC5603", mmc5603_read, BOARD_MMC5603_ADDRESS, 200, 0);
    judge("TMAG5273", tmag5273_read, BOARD_TMAG5273_ADDRESS, 22000, 3);
    whole();
#endif
    for (;;)
        hal_sleep_ms(1000);
}
