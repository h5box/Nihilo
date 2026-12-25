/* Reads the temperature of a busbar joint and answers a PLC. What it may never do: keep the line, tell an old
 * number, or stay hung. The supervisor beside the controller takes the supply from everything if nobody kicks it for
 * a second or two; the transmitter goes off by itself 0.1 s after it was switched on. */
#include "board.h" /* generated from hw/main.nhl */
#include "hal.h"
#include "kelvin.h"
#include "mlx90614_drv.h"
#include "modbus.h"

enum {
    LINE_BAUD = 9600,
    SILENCE_MS = 5, /* 3.5 characters of 10 bits last 3.65 ms */
    EYE_HERTZ = 50000,
    EYE_ADDRESS = 0x5a,
    EYE_START_MS = 300, /* first result 250 ms after the supply */
    EYE_EVERY_MS = 250, /* pauses between the transfers, which disturb its measurement */
    STALE_MS = 1000,    /* a number older than this is told no more */
    EYE_START_LIMIT_MS = 2000,
    EYE_HUNG_MS = 3000,  /* it has worked and is silent for that long: only a cut of its supply can help */
    EYE_DEAD_MS = 20000, /* it has never answered since the start: tried again that often */
    ADDRESS_MS = 300,    /* the switch has to stand still for that long */
    INNER_DOG_MS = 2000,

    /* Thousandths of the signal that come from the bar: 0.95 of black tape times the 96.5 % of the view that a bar of
     * 40 mm fills when it is 25 mm from the case and 27.5 mm from the sensor (figure 30 of the data sheet of the
     * MLX90614). */
    BLACK = 916,
    /* The sensor is trimmed at 3.0 V and reads 0.6 K more for each volt above; it gets 3.33 V. In hundredths. */
    SUPPLY_CENTI = 20,

    NO_TEMPERATURE = 0x7fff, /* 3276.7 C: an alarm for a program that looks at nothing else */
    VERSION = 1,
};

enum { TEMPERATURE, STATE, OWN_TEMPERATURE, SECONDS, ADDRESS, FIRMWARE };
enum { STATE_GOOD, STATE_STARTING, STATE_NO_EYE, STATE_TOO_HOT_INSIDE };

static uint16_t registers[MODBUS_REGISTERS];

static struct {
    bool ever; /* it has answered since the start */
    uint32_t next, good;
} eye;

static struct {
    uint8_t bytes[64];
    size_t n;
    uint32_t last;
} heard;

static struct {
    uint8_t seen, valid;
    uint32_t since;
} address;

static uint32_t answered;

/* ---- eye */

static void eye_forget(uint16_t why) {
    registers[TEMPERATURE] = NO_TEMPERATURE;
    registers[OWN_TEMPERATURE] = NO_TEMPERATURE;
    registers[STATE] = why;
}

/* False: it is hung, and the supervisor may take the supply from it and from this controller. */
static bool eye_poll(uint32_t now) {
    if ((int32_t)(now - eye.next) >= 0) {
        eye.next = now + EYE_EVERY_MS;
        int32_t seen, own;
        if (mlx90614_read(BOARD_BUS, EYE_ADDRESS, &seen, &own) == HAL_OK) {
            seen -= SUPPLY_CENTI;
            own -= SUPPLY_CENTI;
            int32_t bar = bar_centi(seen, own, BLACK);
            registers[TEMPERATURE] = (uint16_t)((bar + (bar < 0 ? -5 : 5)) / 10);
            registers[OWN_TEMPERATURE] = (uint16_t)(own / 10);
            registers[STATE] = own > 8500 ? STATE_TOO_HOT_INSIDE : STATE_GOOD;
            eye.good = now;
            eye.ever = true;
        }
    }
    uint32_t silent = now - eye.good; /* 0 at the start */
    if (silent >= STALE_MS)
        eye_forget(eye.ever || now >= EYE_START_LIMIT_MS ? STATE_NO_EYE : STATE_STARTING);
    return silent < (eye.ever ? EYE_HUNG_MS : EYE_DEAD_MS);
}

/* ---- line */

static void line_send(const uint8_t *bytes, size_t n) {
    while (hal_uart_get(BOARD_MODBUS) >= 0) {
    }
    hal_pin_write(BOARD_TALK, false);
    hal_delay_us(200);
    hal_uart_write(BOARD_MODBUS, bytes, n);
    /* The receiver hears what goes out: the last character has come back when the last stop bit is on the line. */
    uint32_t start = hal_millis();
    for (size_t back = 0; back < n && hal_millis() - start < 2 * n + 4;) {
        if (hal_uart_get(BOARD_MODBUS) >= 0)
            back++;
    }
    hal_delay_us(100);
    hal_pin_write(BOARD_TALK, true);
    while (hal_uart_get(BOARD_MODBUS) >= 0) {
    }
}

/* For the acceptance: the worst way to die. Holds the line, talks nonsense, keeps the inner watchdog quiet and kicks
 * the outer one no more. The module has to let go by itself and come back by itself. */
static void drill(void) {
    static const uint8_t nonsense[] = {0x55, 0x00, 0xff};
    hal_pin_write(BOARD_TALK, false);
    for (;;) {
        hal_watchdog_feed();
        hal_uart_write(BOARD_MODBUS, nonsense, sizeof nonsense);
    }
}

static void line_poll(uint32_t now) {
    for (int c; (c = hal_uart_get(BOARD_MODBUS)) >= 0;) {
        if (heard.n == sizeof heard.bytes) { /* only the end counts */
            heard.n--;
            for (size_t i = 0; i < heard.n; i++)
                heard.bytes[i] = heard.bytes[i + 1];
        }
        heard.bytes[heard.n++] = (uint8_t)c;
        heard.last = now;
    }
    if (heard.n == 0 || now - heard.last < SILENCE_MS)
        return;
    size_t n = heard.n, length = 0;
    heard.n = 0;
    if (address.valid == 0)
        return;
    uint8_t answer[MODBUS_ANSWER_BYTES];
    switch (modbus_hear(heard.bytes, n, address.valid, registers, answer, &length)) {
    case MODBUS_ANSWER:
        line_send(answer, length);
        answered = now;
        break;
    case MODBUS_DRILL:
        drill();
        break;
    case MODBUS_NOT_FOR_US:
        break;
    }
}

/* ---- address */

static uint8_t address_read(void) {
    const hal_pin pins[] = {BOARD_A1, BOARD_A2, BOARD_A3, BOARD_A4, BOARD_A5, BOARD_A6};
    uint8_t number = 0;
    for (int i = 0; i < 6; i++) {
        if (!hal_pin_read(pins[i]))
            number |= (uint8_t)(1 << i);
    }
    return number;
}

static void address_poll(uint32_t now) {
    uint8_t number = address_read();
    if (number != address.seen) {
        address.seen = number;
        address.since = now;
    } else if (now - address.since >= ADDRESS_MS) {
        address.valid = number;
    }
}

/* ---- all */

int main(void) {
    hal_pin_write(BOARD_TALK, true); /* rests high: only a falling edge switches the transmitter on */
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_pin_mode(BOARD_KICK, HAL_OUT);
    hal_pin_mode(BOARD_GOOD, HAL_OUT);
    hal_pin_mode(BOARD_BAD, HAL_OUT);
    const hal_pin levers[] = {BOARD_A1, BOARD_A2, BOARD_A3, BOARD_A4, BOARD_A5, BOARD_A6};
    for (int i = 0; i < 6; i++)
        hal_pin_mode(levers[i], HAL_IN_PULLUP);
    hal_uart_init(BOARD_MODBUS, LINE_BAUD);
    hal_watchdog_start(INNER_DOG_MS);

    uint32_t now = hal_millis();
    registers[FIRMWARE] = VERSION;
    eye_forget(STATE_STARTING);
    hal_i2c_init(BOARD_BUS, EYE_HERTZ);
    eye.next = now + EYE_START_MS;
    hal_delay_us(50); /* for the pull-ups of the levers */
    address.seen = address.valid = address_read();
    address.since = now;

    for (bool kick = false;; kick = !kick) {
        now = hal_millis();
        bool alive = eye_poll(now);
        address_poll(now);
        registers[SECONDS] = (uint16_t)(now / 1000 < 0xffff ? now / 1000 : 0xffff);
        registers[ADDRESS] = address.valid;
        line_poll(hal_millis());

        /* Green flashes once a second while there is a temperature, and at every answer; red: there is none, and
         * in quick beats: the address is 0. */
        bool good = registers[STATE] == STATE_GOOD || registers[STATE] == STATE_TOO_HOT_INSIDE;
        hal_pin_write(BOARD_GOOD, (good && now % 1000 < 60) || (answered && now - answered < 60));
        hal_pin_write(BOARD_BAD, address.valid == 0 ? now % 200 < 100 : !good);

        if (alive)
            hal_pin_write(BOARD_KICK, kick);
        hal_watchdog_feed();
        hal_sleep_ms(1);
    }
}
