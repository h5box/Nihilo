/* Writes the record of a set-up run into the M24C02 of the board, as an I2C controller of 100 kHz: closed is where
 * the encoder reads 0, it counts down while the window opens, and the motor is the strong one. */
#include "nh_model.h"

#define STEP (2500 * NH_NS) /* a quarter of a bit */

typedef struct {
    uint32_t done; /* outlives the supply: it is written once in a scenario, not after every power cut */
    uint32_t step;
    bool late, busy;
    uint32_t quiet;
} state;

/* Address of the chip, address inside, then the record: mark, flags, zero (2), how far a seal springs up, check. */
static const uint8_t bytes[] = {0xa0, 0x00, 0x4f, 0x00, 0x00, 0x00, 0x00, 0x00};
#define COUNT ((int)sizeof bytes)

static uint8_t check(const uint8_t *b, int n) {
    uint8_t crc = 0xff;
    while (n--) {
        crc ^= *b++;
        for (int i = 0; i < 8; i++)
            crc = crc & 0x80 ? (uint8_t)(crc << 1 ^ 0x07) : (uint8_t)(crc << 1);
    }
    return crc;
}

static void power(nh_part *p, void *st, bool on) {
    state *s = st;
    if (on && !s->done)
        nh_wake_at(p, nh_now(p) + NH_MS);
}

/* 1 ms after power-up the bus is still free. Later there is room right after the controller has read the encoder. */
static bool room(nh_part *p, state *s) {
    if (nh_stimulus(p, STIM_CONNECTED) < 0.5) {
        s->late = true;
        nh_wake_at(p, nh_now(p) + 10 * NH_MS);
        return false;
    }
    if (!s->late)
        return true;
    if (nh_level(p, PIN_SDA) && nh_level(p, PIN_SCL)) {
        s->quiet++;
    } else {
        s->quiet = 0;
        s->busy = true;
    }
    if (s->busy && s->quiet >= 5)
        return true;
    nh_wake_at(p, nh_now(p) + 50 * NH_US);
    return false;
}

static void wake(nh_part *p, void *st) {
    state *s = st;
    if (s->step == 0 && !room(p, s))
        return;
    uint32_t n = s->step++;
    const uint32_t bits = (uint32_t)COUNT * 9;
    if (n == 0) { /* START */
        nh_drive(p, PIN_SDA, NH_LOW);
    } else if (n <= bits * 4) {
        uint32_t bit = (n - 1) / 4, phase = (n - 1) % 4, byte = bit / 9, i = bit % 9;
        uint8_t record[COUNT];
        for (int k = 0; k < COUNT; k++)
            record[k] = bytes[k];
        if (nh_stimulus(p, STIM_WEAK) > 0.5)
            record[3] |= 0x02;
        record[6] = (uint8_t)(nh_stimulus(p, STIM_SEAL) + 0.5);
        record[COUNT - 1] = check(record + 2, COUNT - 3);
        uint8_t value = record[byte];
        if (phase == 0)
            nh_drive(p, PIN_SCL, NH_LOW);
        else if (phase == 1) /* the ninth bit is the answer of the chip */
            nh_drive(p, PIN_SDA, i < 8 && !(value & 0x80 >> i) ? NH_LOW : NH_Z);
        else if (phase == 2)
            nh_drive(p, PIN_SCL, NH_Z);
    } else if (n == bits * 4 + 1) { /* STOP */
        nh_drive(p, PIN_SCL, NH_LOW);
    } else if (n == bits * 4 + 2) {
        nh_drive(p, PIN_SDA, NH_LOW);
    } else if (n == bits * 4 + 3) {
        nh_drive(p, PIN_SCL, NH_Z);
    } else if (n == bits * 4 + 4) {
        nh_drive(p, PIN_SDA, NH_Z);
        /* The memory writes for 5 ms. Without its supply meanwhile it has nothing, and it is done again. */
        nh_wake_at(p, nh_now(p) + 6 * NH_MS);
        return;
    } else {
        s->done = 1;
        return;
    }
    nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model fitted = {
    .name = "fitted", .state_size = sizeof(state), .keeps = sizeof(uint32_t), .power = power, .wake = wake};
