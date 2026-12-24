/* Starts a chip over SPI as its datasheet says and prints, for ever, accelerations in mg and
 * rates in tenths of a degree a second. */
#include "nh_model.h"
#include <stdio.h>

typedef struct transfer {
    uint8_t second, n, out[2]; /* on which select line, how many bytes, the first two */
    uint32_t pause_us;         /* after it */
    char name;                 /* what is told is printed behind this letter, if there is one */
    uint8_t at;                /* where it begins */
    int32_t full;              /* what a word of 32768 stands for; 0: a byte is told */
    bool big;                  /* the upper byte comes first */
} transfer;

static const transfer BMI088[] = {
    {0, 3, {0x80, 0}, 10},                 /* a dummy: the rising edge at its end is what counts */
    {0, 3, {0x80, 0}, 30000, 'A', 2},      /* identity; the gyroscope takes 30 ms to wake */
    {1, 2, {0x80, 0}, 10, 'G', 1},         /* identity */
    {0, 2, {0x7c, 0}, 500},                /* wake up */
    {0, 2, {0x7d, 4}, 10},                 /* on */
    {0, 2, {0x41, 0}, 10},                 /* 3 g */
    {0, 2, {0x53, 0x0a}, 10},              /* INT1 is an output, active high */
    {0, 2, {0x58, 0x04}, 10},              /* and tells of new data */
    {1, 2, {0x0f, 2}, 10},                 /* 500 degrees/s */
    {1, 2, {0x10, 2}, 10},                 /* 1000 a second */
    {1, 2, {0x15, 0x80}, 10},              /* tells of new data */
    {1, 2, {0x16, 0x0d}, 10},              /* INT3 push-pull, active high */
    {1, 2, {0x18, 0x01}, 20000},           /* and it is that pin */
    {0, 8, {0x92, 0}, 10, 'a', 2, 3000},   /* for ever from here */
    {1, 7, {0x82, 0}, 5000, 'g', 1, 5000}, /* until here */
};
static const transfer ICM42688[] = {
    {0, 2, {0x4c, 0x33}, 10},                    /* no I2C on these wires */
    {0, 2, {0xf5, 0}, 10, 'I', 1},               /* identity */
    {0, 2, {0x4f, 0x47}, 10},                    /* 500 degrees/s, 200 Hz */
    {0, 2, {0x50, 0x68}, 10},                    /* 2 g, 100 Hz */
    {0, 2, {0x14, 0x03}, 10},                    /* INT1 push-pull, active high */
    {0, 2, {0x64, 0x00}, 10},                    /* as 14.50 asks */
    {0, 2, {0x65, 0x08}, 10},                    /* INT1 tells of new data */
    {0, 2, {0x4e, 0x0f}, 40000},                 /* both on */
    {0, 7, {0x9f, 0}, 10, 'a', 1, 2000, true},   /* for ever from here */
    {0, 7, {0xa5, 0}, 5000, 'g', 1, 5000, true}, /* until here */
};
static const transfer LSM6DS3[] = {
    {0, 2, {0x8f, 0}, 15000},              /* waits */
    {0, 2, {0x8f, 0}, 10, 'I', 1},         /* identity */
    {0, 2, {0x12, 0x44}, 10},              /* both bytes of a word belong together */
    {0, 2, {0x13, 0x04}, 10},              /* no I2C on these wires */
    {0, 2, {0x0b, 0x80}, 10},              /* pulses instead of levels */
    {0, 2, {0x0d, 0x01}, 10},              /* INT1: accelerometer */
    {0, 2, {0x0e, 0x02}, 10},              /* INT2: gyroscope */
    {0, 2, {0x10, 0x40}, 10},              /* 2 g, 104 Hz */
    {0, 2, {0x11, 0x54}, 45000},           /* 500 degrees/s, 208 Hz */
    {0, 7, {0xa2, 0}, 10, 'g', 1, 5734},   /* for ever from here: 17.5 thousandths */
    {0, 7, {0xa8, 0}, 5000, 'a', 1, 1999}, /* until here: 0.061 mg */
};
static const transfer QMI8658[] = {
    {0, 2, {0x80, 0}, 15000},              /* waits */
    {0, 2, {0xcd, 0}, 10, 'R', 1},         /* it has started well */
    {0, 2, {0x80, 0}, 10, 'I', 1},         /* identity */
    {0, 2, {0x02, 0x70}, 10},              /* one register after the other, INT2 on */
    {0, 2, {0x03, 0x05}, 10},              /* 2 g, 224 Hz */
    {0, 2, {0x04, 0x55}, 10},              /* 512 degrees/s, 224 Hz */
    {0, 2, {0x08, 0x03}, 170000},          /* both on */
    {0, 7, {0xbb, 0}, 10, 'g', 1, 5120},   /* for ever from here */
    {0, 7, {0xb5, 0}, 5000, 'a', 1, 2000}, /* until here */
};
static const transfer LIS2DW12[] = {
    {0, 2, {0x8f, 0}, 20000},              /* waits */
    {0, 2, {0x8f, 0}, 10, 'I', 1},         /* identity */
    {0, 2, {0x21, 0x0e}, 10},              /* both bytes of a word belong together, no I2C */
    {0, 2, {0x23, 0x01}, 10},              /* INT1 tells of new data */
    {0, 2, {0x3f, 0xa0}, 10},              /* with a pulse */
    {0, 2, {0x25, 0x04}, 10},              /* 2 g with little noise */
    {0, 2, {0x20, 0x54}, 25000},           /* 100 Hz */
    {0, 2, {0xa6, 0}, 10, 'T', 1},         /* for ever from here: 1 degree from 25 on */
    {0, 7, {0xa8, 0}, 5000, 'a', 1, 1999}, /* until here: 0.061 mg */
};
static const transfer LSM6DSV[] = {
    {0, 2, {0x8f, 0}, 15000},              /* waits */
    {0, 2, {0x8f, 0}, 10, 'I', 1},         /* identity */
    {0, 2, {0x03, 0x01}, 10},              /* no I2C on these wires */
    {0, 2, {0x13, 0x02}, 10},              /* pulses instead of levels */
    {0, 2, {0x0d, 0x01}, 10},              /* INT1: accelerometer */
    {0, 2, {0x0e, 0x02}, 10},              /* INT2: gyroscope */
    {0, 2, {0x15, 0x02}, 10},              /* 500 degrees/s */
    {0, 2, {0x10, 0x06}, 10},              /* 2 g, 120 Hz */
    {0, 2, {0x11, 0x07}, 45000},           /* 240 Hz */
    {0, 7, {0xa2, 0}, 10, 'g', 1, 5734},   /* for ever from here: 17.5 thousandths */
    {0, 7, {0xa8, 0}, 5000, 'a', 1, 1999}, /* until here: 0.061 mg */
};
static const struct {
    const transfer *all;
    uint8_t n;
} STORY[] = {{BMI088, sizeof BMI088 / sizeof(transfer)},     {ICM42688, sizeof ICM42688 / sizeof(transfer)},
             {LSM6DS3, sizeof LSM6DS3 / sizeof(transfer)},   {QMI8658, sizeof QMI8658 / sizeof(transfer)},
             {LIS2DW12, sizeof LIS2DW12 / sizeof(transfer)}, {LSM6DSV, sizeof LSM6DSV / sizeof(transfer)}};

typedef struct reader {
    uint8_t step, half, got[8];
    bool ended;
    uint8_t sent;
} reader;

static void tell(nh_part *p, const reader *r, const transfer *t) {
    char text[60];
    int n = snprintf(text, sizeof text, "%c", t->name);
    if (!t->name)
        return;
    if (!t->full)
        n += snprintf(text + n, sizeof text - (size_t)n, "%02x", r->got[t->at]);
    for (int i = 0; t->full && i < 3; i++) {
        const uint8_t *two = r->got + t->at + 2 * i;
        int word = (int16_t)(t->big ? two[0] << 8 | two[1] : two[1] << 8 | two[0]);
        n += snprintf(text + n, sizeof text - (size_t)n, " %d", (word * t->full + (word < 0 ? -16384 : 16384)) / 32768);
    }
    for (int i = 0; i < n; i++)
        nh_console(p, (uint8_t)text[i]);
    nh_console(p, ' ');
}

static void send(nh_part *p, reader *r) {
    const transfer *t = &STORY[(int)nh_stimulus(p, STIM_CHIP)].all[r->step];
    uint8_t mode = nh_stimulus(p, STIM_MODE) > 0.5 ? NH_CPOL | NH_CPHA : 0;
    uint8_t byte = r->sent < 2 ? t->out[r->sent] : 0;
    nh_msg m = nh_spi_word(byte, 8, (uint32_t)(nh_stimulus(p, STIM_PERIOD) * NH_S), mode);
    nh_send(p, t->second ? PORT_BUS_2 : PORT_BUS_1, &m);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    reader *r = state;
    const transfer *t = &STORY[(int)nh_stimulus(p, STIM_CHIP)].all[r->step];
    (void)port;
    r->got[r->sent++] = (uint8_t)nh_value(m);
    if (r->sent < t->n) {
        send(p, r);
        return;
    }
    r->half = (uint16_t)(16 * t->n + 1);
    nh_wake_at(p, nh_now(p) + 100 * NH_NS);
}

static void wake(nh_part *p, void *state) {
    reader *r = state;
    int story = (int)nh_stimulus(p, STIM_CHIP), last = STORY[story].n - 1;
    const transfer *t = &STORY[story].all[r->step];
    nh_time half = (nh_time)(nh_stimulus(p, STIM_PERIOD) * NH_S / 2);
    bool mode3 = nh_stimulus(p, STIM_MODE) > 0.5;
    int select = t->second ? PIN_CS_2 : PIN_CS_1;
    int bit = r->half - 1;
    if (r->ended) {
        r->ended = false;
        r->step = r->step < last ? r->step + 1 : (uint8_t)(last - 1);
        r->half = 0;
        nh_wake_at(p, nh_now(p) + 1);
        return;
    }
    if (r->half == 0) {
        nh_drive(p, select, NH_LOW);
        nh_drive(p, PIN_MOSI, t->out[0] >> 7 ? NH_HIGH : NH_LOW);
        for (int i = 0; i < 8; i++)
            r->got[i] = 0;
    } else if (bit == 0 && nh_stimulus(p, STIM_WORDS) > 0.5) {
        r->sent = 0;
        send(p, r);
        nh_wake_at(p, NH_NEVER);
        return;
    } else if (bit < 16 * t->n) {
        /* Data changes as the clock falls and is taken as it rises. */
        bool rises = mode3 ? bit & 1 : !(bit & 1);
        int place = (bit + (mode3 ? 0 : 1)) / 2, byte = place / 8;
        if (rises) {
            int now = bit / 2;
            bool level = nh_level(p, t->second ? PIN_MISO_2 : PIN_MISO_1);
            r->got[now / 8] = (uint8_t)(r->got[now / 8] << 1 | level);
        } else if (byte < t->n) {
            nh_drive(p, PIN_MOSI, byte < 2 && t->out[byte] >> (7 - place % 8) & 1 ? NH_HIGH : NH_LOW);
        }
        nh_drive(p, PIN_SCK, rises ? NH_HIGH : NH_LOW);
    } else {
        nh_drive(p, select, NH_HIGH);
        tell(p, r, t);
        r->ended = true;
        nh_wake_at(p, nh_now(p) + t->pause_us * NH_US);
        return;
    }
    r->half++;
    nh_wake_at(p, nh_now(p) + half);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_drive(p, PIN_CS_1, NH_HIGH);
    nh_drive(p, PIN_CS_2, NH_HIGH);
    nh_drive(p, PIN_SCK, nh_stimulus(p, STIM_MODE) > 0.5 ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + 5 * NH_MS);
}

const nh_model reader_model = {
    .name = "reader", .state_size = sizeof(reader), .power = power, .wake = wake, .heard = heard};
