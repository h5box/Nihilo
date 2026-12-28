/* Asks the modules 1 to MODULES in turn for their temperature, Modbus RTU at 9600 baud, and shows what the hottest has,
 * how many answer, and who does not. A module that missed one turn may have been disturbed; one that missed two is
 * told. */
#include "board.h"
#include "hal.h"
#include "oled.h"

#ifndef MODULES
#define MODULES 60
#endif

enum {
    DISPLAY = 0x3c,
    BAUD = 9600,
    CHARACTER_US = 1042,
    ANSWER_BYTES = 9,
    /* the line needs 0.2 to 0.27 s for its 24 V, then the supervisor of a module keeps its controller without supply
       for up to 300 ms */
    MODULES_UP_MS = 600,
    /* A module begins 5 ms after the question, and 22 ms after it at the latest: its clock 2.2 % slow, a new reading
       due, and its sensor holds the bus, which costs two times 5 ms. A clock 2.2 % fast has 28 ms here. */
    WAIT_MS = 30,
    FINISH_MS = 12, /* more for one that has begun: its 9 characters take 9.6 ms with the slowest clock */
    PAUSE_MS = 4,   /* 3.5 characters */
    NO_TEMPERATURE = 0x7fff,
    COLUMNS = 16,
};

typedef enum { GOOD, NO_EYE, GARBLED, SILENT, UNKNOWN } verdict;

static int16_t tenths[MODULES + 1];
static uint8_t told[MODULES + 1], missed[MODULES + 1];

static uint16_t crc16(const uint8_t *bytes, size_t n) {
    uint16_t crc = 0xffff;
    while (n--) {
        crc ^= *bytes++;
        for (int i = 0; i < 8; i++)
            crc = crc & 1 ? (uint16_t)(crc >> 1 ^ 0xa001) : (uint16_t)(crc >> 1);
    }
    return crc;
}

static void rest(uint32_t ms) {
    for (uint32_t began = hal_millis(); hal_millis() - began < ms;)
        hal_idle();
}

static verdict ask(uint8_t address) {
    uint8_t bytes[16] = {address, 3, 0, 0, 0, 2};
    uint16_t crc = crc16(bytes, 6);
    bytes[6] = (uint8_t)crc;
    bytes[7] = (uint8_t)(crc >> 8);
    hal_pin_write(BOARD_TALK, true);
    hal_delay_us(20);
    uint32_t began = hal_micros();
    hal_uart_write(BOARD_MODBUS, bytes, 8);
    while (hal_micros() - began < 8 * CHARACTER_US + 60) {
    }
    hal_pin_write(BOARD_TALK, false);
    while (hal_uart_get(BOARD_MODBUS) >= 0) {
    }

    size_t n = 0;
    uint32_t damaged = hal_uart_damaged(BOARD_MODBUS);
    uint32_t start = hal_millis(), last = start;
    while (hal_millis() - start < WAIT_MS + (n ? FINISH_MS : 0) && (n == 0 || hal_millis() - last < PAUSE_MS)) {
        int c = hal_uart_get(BOARD_MODBUS);
        if (c < 0)
            continue;
        if (n < sizeof bytes)
            bytes[n] = (uint8_t)c;
        n++;
        last = hal_millis();
    }
    /* Two that talk at once spoil each other's stop bits, and such characters never get here. */
    if (n == 0)
        return hal_uart_damaged(BOARD_MODBUS) == damaged ? SILENT : GARBLED;
    if (n != ANSWER_BYTES || crc16(bytes, ANSWER_BYTES) != 0 || bytes[0] != address || bytes[1] != 3 || bytes[2] != 4)
        return GARBLED;
    int16_t value = (int16_t)(bytes[3] << 8 | bytes[4]);
    if (value == NO_TEMPERATURE)
        return NO_EYE;
    tenths[address] = value;
    return GOOD;
}

typedef struct {
    char text[COLUMNS + 1];
    int at;
} row;

static void say(row *r, const char *text) {
    while (*text && r->at < COLUMNS)
        r->text[r->at++] = *text++;
}

static void say_number(row *r, int value) {
    char digits[7];
    int n = sizeof digits - 1;
    digits[n] = 0;
    int size = value < 0 ? -value : value;
    do
        digits[--n] = (char)('0' + size % 10);
    while (size /= 10);
    if (value < 0)
        digits[--n] = '-';
    say(r, digits + n);
}

static bool lit;

/* Lines 0 to 7 in small letters. What stands there already is not written again. */
static void show(uint8_t line, row *r) {
    static char stands[8][COLUMNS];
    while (r->at < COLUMNS)
        r->text[r->at++] = ' ';
    r->text[COLUMNS] = 0;
    bool same = true;
    for (int i = 0; i < COLUMNS; i++)
        same = same && stands[line][i] == r->text[i];
    if (same || !lit)
        return;
    lit = oled_text(BOARD_BUS, DISPLAY, 0, line, 1, r->text) == 0;
    for (int i = 0; i < COLUMNS; i++)
        stands[line][i] = lit ? r->text[i] : 0;
}

/* "silent 3 4 17 +12": as many as fit, and how many more there are. */
static void list(uint8_t line, const char *word, verdict what) {
    row r = {.at = 0};
    int left = 0;
    for (int a = 1; a <= MODULES; a++)
        left += told[a] == what;
    if (left)
        say(&r, word);
    for (int a = 1; a <= MODULES && left; a++) {
        if (told[a] != what)
            continue;
        if (r.at + 3 > COLUMNS - (left > 1 ? 4 : 0)) {
            say(&r, " +");
            say_number(&r, left);
            break;
        }
        say(&r, " ");
        say_number(&r, a);
        left--;
    }
    show(line, &r);
}

static void show_all(void) {
    int hottest = 0, good = 0;
    for (int a = 1; a <= MODULES; a++) {
        if (told[a] != GOOD)
            continue;
        good++;
        if (!hottest || tenths[a] > tenths[hottest])
            hottest = a;
    }
    row r = {.at = 0};
    if (hottest) {
        say(&r, "No ");
        say_number(&r, hottest);
        say(&r, ": ");
        if (tenths[hottest] < 0)
            say(&r, "-");
        int size = tenths[hottest] < 0 ? -tenths[hottest] : tenths[hottest];
        say_number(&r, size / 10);
        say(&r, ".");
        say_number(&r, size % 10);
        say(&r, OLED_DEGREE "C");
    }
    show(0, &r);
    r = (row){.at = 0};
    say_number(&r, good);
    say(&r, " of ");
    say_number(&r, MODULES);
    show(2, &r);
    list(4, "silent", SILENT);
    list(5, "garbled", GARBLED);
    list(6, "blind", NO_EYE);
}

int main(void) {
    hal_pin_write(BOARD_TALK, false);
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_uart_init(BOARD_MODBUS, BAUD);
    hal_i2c_init(BOARD_BUS, 400000);
    hal_watchdog_start(1000);
    for (int a = 1; a <= MODULES; a++)
        told[a] = UNKNOWN;
    rest(MODULES_UP_MS);
    for (;;) {
        if (!lit)
            lit = oled_init(BOARD_BUS, DISPLAY) == 0;
        for (uint8_t a = 1; a <= MODULES; a++) {
            verdict now = ask(a);
            missed[a] = now == GOOD ? 0 : (uint8_t)(missed[a] + (missed[a] < 2));
            if (now == GOOD || missed[a] == 2)
                told[a] = now;
            rest(PAUSE_MS);
            hal_watchdog_feed();
        }
        show_all();
    }
}
