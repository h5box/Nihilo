/* The four TMC2209 on their one wire. Registers after chapter 5 of the datasheet, revision 1.03. */
#include "board.h"
#include "hal_half.h"
#include "printer.h"

enum {
    BAUD = 115200,
    GCONF = 0x00,
    GSTAT = 0x01,
    IFCNT = 0x02,
    IHOLD_IRUN = 0x10,
    CHOPCONF = 0x6c,
    DRV_STATUS = 0x6f,
    WRITE = 0x80,
    ANSWER_US = 3000,
    /* The wire tells the steps, not MS1 and MS2, which are the address; PDN_UART is the wire alone; own reference;
       filtered steps. */
    HOW = 1 << 6 | 1 << 7 | 1 << 8,
    /* All of the 1.08 A while it runs, and a third when it has stood for a moment. */
    CURRENTS = 10 | 31 << 8 | 8 << 16,
    /* Sixteenths, drawn as 256ths, for the rest as the chip comes. */
    CHOPS = 0x14000053,
    /* 150 C; a short to ground or to the supply in either winding. Bit 0 warns at 120 C, bits 6 and 7 tell of wires
       that are open, only while it turns. */
    TOO_HOT = 1 << 1,
    SHORTED = 0xf << 2,
};

static const char *const SILENT[AXES] = {"motor X: no answer from its driver", "motor Y: no answer from its driver",
                                         "motor Z: no answer from its driver", "motor E: no answer from its driver"};
static const char *const BURNS[AXES] = {"motor X: driver too hot", "motor Y: driver too hot", "motor Z: driver too hot",
                                        "motor E: driver too hot"};
static const char *const SHORTS[AXES] = {"motor X: short in its wires", "motor Y: short in its wires",
                                         "motor Z: short in its wires", "motor E: short in its wires"};
static const char *const RESTARTED[AXES] = {"motor X: its supply was away", "motor Y: its supply was away",
                                            "motor Z: its supply was away", "motor E: its supply was away"};

static uint8_t crc(const uint8_t *bytes, int n) {
    uint8_t sum = 0;
    for (int i = 0; i < n; i++)
        for (int bit = 0; bit < 8; bit++)
            sum = (uint8_t)(sum << 1 ^ ((sum >> 7 ^ bytes[i] >> bit) & 1 ? 7 : 0));
    return sum;
}

/* After twelve bits of silence a driver begins to listen anew, whatever was on the wire before. */
static void hush(void) {
    hal_delay_us(12 * 1000000 / BAUD + 5);
}

static void put(int axis, uint8_t reg, uint32_t value) {
    uint8_t m[8] = {5,
                    (uint8_t)axis,
                    reg | WRITE,
                    (uint8_t)(value >> 24),
                    (uint8_t)(value >> 16),
                    (uint8_t)(value >> 8),
                    (uint8_t)value,
                    0};
    m[7] = crc(m, 7);
    hush();
    hal_half_write(BOARD_TMC, m, sizeof m);
}

static bool get(int axis, uint8_t reg, uint32_t *value) {
    uint8_t m[4] = {5, (uint8_t)axis, reg, 0}, a[8];
    m[3] = crc(m, 3);
    while (hal_half_get(BOARD_TMC) >= 0)
        ;
    hush();
    hal_half_write(BOARD_TMC, m, sizeof m);
    uint32_t since = hal_micros();
    for (int n = 0; n < 8;) {
        int c = hal_half_get(BOARD_TMC);
        if (c >= 0)
            a[n++] = (uint8_t)c;
        else if (hal_micros() - since > ANSWER_US)
            return false;
    }
    if (a[0] != 5 || a[1] != 0xff || a[2] != reg || crc(a, 7) != a[7])
        return false;
    *value = (uint32_t)a[3] << 24 | (uint32_t)a[4] << 16 | (uint32_t)a[5] << 8 | a[6];
    return true;
}

const char *drivers_init(void) {
    hal_half_init(BOARD_TMC, BAUD, HAL_NO_PIN);
    for (int i = 0; i < AXES; i++) {
        uint32_t before, after;
        if (!get(i, IFCNT, &before))
            return SILENT[i];
        put(i, GCONF, HOW);
        put(i, CHOPCONF, CHOPS);
        put(i, IHOLD_IRUN, CURRENTS);
        put(i, GSTAT, 7);
        /* It counts what it has understood. */
        if (!get(i, IFCNT, &after) || ((after - before) & 255) != 4)
            return SILENT[i];
    }
    return NULL;
}

const char *drivers_look(void) {
    static int turn;
    int i = turn;
    turn = (turn + 1) % AXES;
    uint32_t state, resets;
    /* A spark may take one answer, not two. */
    if (!get(i, DRV_STATUS, &state) && !get(i, DRV_STATUS, &state))
        return SILENT[i];
    if (!get(i, GSTAT, &resets) && !get(i, GSTAT, &resets))
        return SILENT[i];
    if (resets & 1)
        return RESTARTED[i];
    if (state & TOO_HOT)
        return BURNS[i];
    if (state & SHORTED)
        return SHORTS[i];
    return NULL;
}
