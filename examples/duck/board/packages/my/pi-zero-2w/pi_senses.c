/* What a second program on the computer does: it reads 24 bytes from the board over SPI every 10 ms, with the clock of
 * 122 kHz (250 MHz / 2048), mode 0, and looks at three pins.
 *
 * The clock is made edge by edge, because the board answers by its program and not by a unit for SPI. */
#include "nh_model.h"

#define HALF (4096 * NH_NS)
#define BYTES 24

typedef struct {
    uint32_t starts; /* kept while it is off */
    uint8_t in[BYTES];
    uint16_t bit; /* 0: waits; else edges since the select line fell */
    nh_time next, asked;
    uint32_t asks, right_new, wrong, askew, ghosts;
    uint8_t last, sensor;
    bool off, low, told;
} senses;

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}
static void number(nh_part *p, int n) {
    char digits[12];
    int k = 0;
    if (n < 0)
        nh_console(p, '-'), n = -n;
    do
        digits[k++] = (char)('0' + n % 10);
    while (n /= 10);
    while (k)
        nh_console(p, (uint8_t)digits[--k]);
}
static void fixed(nh_part *p, int n, int one) {
    if (n < 0)
        nh_console(p, '-'), n = -n;
    number(p, n / one), nh_console(p, '.');
    for (n %= one, one /= 10; one; one /= 10)
        nh_console(p, (uint8_t)('0' + n / one % 10));
}
static int word(const uint8_t *b) {
    return (int16_t)(b[0] | b[1] << 8);
}

/* CRC-16/XMODEM, as the board counts it */
static uint16_t check(const uint8_t *b, int n) {
    uint16_t crc = 0;
    while (n--) {
        crc = (uint16_t)(crc ^ *b++ << 8);
        for (int i = 0; i < 8; i++)
            crc = (uint16_t)(crc & 0x8000 ? crc << 1 ^ 0x1021 : crc << 1);
    }
    return crc;
}

/* d5 0c | up x y z in 1/16384 | turning x y z in 0.1 degrees/s | roll pitch in 0.01 degrees | battery in 10 mV: 1 byte
 * above 5 V | state | count | what is to be known about the sensor | crc */
static void answer(nh_part *p, senses *s) {
    const uint8_t *b = s->in;
    bool sound = b[0] == 0xd5 && b[1] == 0x0c && check(b, BYTES - 2) == (uint16_t)(b[22] | b[23] << 8);
    s->right_new += sound && b[20] != s->last;
    if (++s->asks % 100 == 0) {
        number(p, (int)s->right_new), say(p, " of 100 answers are right and new\r\n");
        s->right_new = 0;
    }
    if (!sound) {
        if (s->wrong++ < 5)
            say(p, "WRONG: answer over SPI\r\n");
        return;
    }
    s->last = b[20];
    if (nh_stimulus(p, STIM_COMPARE) > 0.5) {
        double r = word(b + 14) / 100.0 - nh_stimulus(p, STIM_ROLL),
               q = word(b + 16) / 100.0 - nh_stimulus(p, STIM_PITCH);
        if (r * r + q * q > 4 && s->askew++ < 5)
            say(p, "MORE THAN 2 DEGREES OFF\r\n");
    }
    if (nh_stimulus(p, STIM_TURNS) > 0.5) {
        const double turns[3] = {nh_stimulus(p, STIM_TURN_X), nh_stimulus(p, STIM_TURN_Y), nh_stimulus(p, STIM_TURN_Z)};
        bool ghost = false;
        for (int i = 0; i < 3; i++) {
            double e = word(b + 8 + 2 * i) / 10.0 - turns[i];
            ghost |= e > 0.5 || e < -0.5;
        }
        if (ghost && s->ghosts++ < 5)
            say(p, "TOLD OF A TURN THAT IS NOT THERE\r\n");
    }
    if ((b[21] ^ s->sensor) & 1)
        say(p, b[21] & 1 ? "the sensor is not measured yet\r\n" : "the sensor is measured\r\n");
    if (b[21] & ~s->sensor & 2)
        say(p, "THE SENSOR IS BAD\r\n");
    if ((b[21] ^ s->sensor) & 4)
        say(p, b[21] & 4 ? "nobody has said what is level\r\n" : "it knows what is level\r\n");
    s->sensor = b[21];
    if (nh_stimulus(p, STIM_TELL) < 0.5)
        return;
    say(p, "up="), number(p, word(b + 2)), nh_console(p, ','), number(p, word(b + 4)), nh_console(p, ','),
        number(p, word(b + 6));
    say(p, " turn="), fixed(p, word(b + 8), 10), nh_console(p, ','), fixed(p, word(b + 10), 10), nh_console(p, ',');
    fixed(p, word(b + 12), 10);
    say(p, " battery="), fixed(p, 500 + 4 * b[18], 100);
    say(p, " state="), number(p, b[19]), say(p, " n="), number(p, b[20]), say(p, "\r\n");
}

static void pins(nh_part *p, senses *s) {
    bool off = !nh_level(p, PIN_GPIO17), low = !nh_level(p, PIN_GPIO22);
    if (off && !s->off)
        say(p, "PUT YOUR FILES IN ORDER\r\n");
    if (low && !s->low)
        say(p, "battery is getting low\r\n");
    s->off = off, s->low = low;
}

static void power(nh_part *p, void *state, bool on) {
    senses *s = state;
    if (!on)
        return;
    if (s->starts++)
        say(p, "\r\nRESTART: 5 V were gone\r\n");
    nh_drive(p, PIN_GPIO8, NH_HIGH);
    nh_drive(p, PIN_GPIO11, NH_LOW);
    nh_pull(p, PIN_GPIO9, NH_LOW);
    nh_pull(p, PIN_GPIO17, NH_HIGH);
    nh_pull(p, PIN_GPIO22, NH_HIGH);
    s->next = nh_now(p) + 200 * NH_MS; /* the board needs a moment, the computer much longer */
    nh_wake_at(p, s->next);
}

static void wake(nh_part *p, void *state) {
    senses *s = state;
    if (!s->bit) {
        double pace = nh_stimulus(p, STIM_PACE);
        pins(p, s);
        if (pace < 1 || nh_now(p) - s->asked < NH_S / pace - NH_MS) {
            s->next += 10 * NH_MS;
            nh_wake_at(p, s->next);
            return;
        }
        s->asked = nh_now(p);
        for (int i = 0; i < BYTES; i++)
            s->in[i] = 0;
        nh_drive(p, PIN_GPIO8, NH_LOW);
        s->bit = 1;
        nh_wake_at(p, nh_now(p) + 2 * HALF);
        return;
    }
    int edge = s->bit - 1, bit = edge / 2;
    if (bit == 8 * BYTES) {
        nh_drive(p, PIN_GPIO8, NH_HIGH);
        answer(p, s);
        s->bit = 0, s->next += 10 * NH_MS;
        nh_wake_at(p, s->next);
        return;
    }
    if (edge % 2 == 0) {
        if (nh_level(p, PIN_GPIO9))
            s->in[bit / 8] |= (uint8_t)(0x80 >> bit % 8);
        nh_drive(p, PIN_GPIO11, NH_HIGH);
    } else {
        nh_drive(p, PIN_GPIO11, NH_LOW);
    }
    s->bit++;
    nh_wake_at(p, nh_now(p) + HALF);
}

const nh_model pi_senses = {
    .name = "Raspberry Pi Zero 2 W, senses",
    .state_size = sizeof(senses),
    .keeps = sizeof(uint32_t),
    .power = power,
    .wake = wake,
};
