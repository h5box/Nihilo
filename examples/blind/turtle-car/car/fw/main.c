/* The turtle car: collects arrows, then walks them.
 *
 * Everything runs in main(). beat() goes round every 4 ms: gyro, table eyes, keys, cell, watchdog; in between it looks
 * once a millisecond at the four forks that see the slotted discs. All that moves the car is in walk(), and all that
 * stops it comes back as the reason why.
 *
 * Which car this is, is not known here. The forks may be eight times as strong as each other, the slots narrow or wide,
 * the axle a little high; so nothing below relies on the level of a pin or on how two forks lie to each other. Each
 * fork counts for itself, each wheel has a reckoning of where it should be, and what does not fit together stops the
 * car.
 */
#include "board.h" /* generated from hw/main.nhl */
#include "button.h"
#include "buzzer.h"
#include "hal.h"
#include "hal_sleep.h"
#include "hal_spi.h"
#include "hal_store.h"

/* There is no C library on this chip. */
float sqrtf(float x);
static float fabsf(float x) {
    return x < 0 ? -x : x;
}
static float smaller(float a, float b) {
    return a < b ? a : b;
}
static float larger(float a, float b) {
    return a > b ? a : b;
}

/* ------------------------------------------------------------------ numbers of this car */

#define STEP_MM 100.0f
#define TURN_DEG 90.0f
#define MOST_STEPS 64
/* A tyre of 65 mm, 20 slots: a slot or a bar of the disc goes by. */
#define HALF_MM (3.14159265f * 65.0f / 40.0f)
/* Half the distance of the tyres, as mm for each degree that the car turns. */
#define MM_PER_DEG (65.0f * 3.14159265f / 180.0f)

#define BEAT_MS 4
#define PWM_HERTZ 20000
#define REST_MS 350  /* between two steps, so that a child sees them one by one */
#define THINK_MS 400 /* after GO: the finger leaves the key, the gyro is measured at rest */
/* A wheel that is driven, in the end with all that the cell has, and shows no edge for so long is held. */
#define STUCK_MS 440
#define PUSH_PER_S 25.0f /* volts that a wheel gets more for each second in which it should have moved and has not */
#define LAST_MM_S 30.0f  /* a move does not slow down to nothing: a sticking gear would stop short of the end */
#define LAST_DEG_S 30.0f
#define LAST_LONG 4.0f /* mm or degrees at that speed */
#define SLEEP_MS (5 * 60 * 1000u)
#define SLEEP_CHARGING_MS (10 * 1000u) /* it cannot walk there, and any key wakes it up */
#define DOZE_MS 2000                   /* without a key: then the controller sleeps between two looks at the keys */
#define LOOK_MS 10                     /* from one of those looks to the next */
/* The same at the charger, after it has switched itself off. A look costs what the crystal takes to start, 5 ms and 60
 * uC: so it looks often for two minutes, less often for an hour, and then, for a cell that is too cold to be charged
 * has to bear it, still less. A tap of a finger lasts 50 to 100 ms, a very quick one 40: that is missed only after that
 * hour. */
#define SLEEP_LOOK_MS 15
#define SLEEP_LATER_LOOK_MS 25
#define SLEEP_LAST_LOOK_MS 45
#define SLEEP_SOON_MS (2 * 60 * 1000u)
#define SLEEP_LATER_MS (60 * 60 * 1000u)
#define CELL_LOW_MV 3450   /* at rest: blink, and do not start */
#define CELL_EMPTY_MV 3150 /* under load: stop */
/* An eye sees the table if switching its light on adds this much to its voltage, and at least a quarter of what
 * it added when the car was started. 65536 is 3.3 V. */
#define EYE_LEAST (65536 * 70 / 3300)

/* What the motors need: volts for each mm/s of a tyre, and what the gear of a usual one takes at any speed. That
 * differs from 0.25 V to 1.2 V; each wheel learns its own. At rest a gear may hold harder than it turns, up to twice as
 * hard as far as this program has been tried: feel_gears() measures that before each program, and test_wheels() shows
 * it to who builds the car. */
#define VOLTS_PER_MM_S 0.00635f
#define VOLTS_FRICTION 0.55f
#define VOLTS_HOLD 0.55f
#define START_PER_S 3.0f /* volts more for each second until a wheel that starts has shown its first edge */
#define FEEL_S 0.36f     /* in which feel_gears() has reached what the cell has */
#define ROLL_S 0.08f     /* in which a usual wheel follows a new voltage; between 0.05 and 0.12 s */

/* Of a fork, in steps of 3.3 V / 65536: the weakest piece gives 0.24 V when a slot is open, the strongest 1.9 V. */
#define SWING_FIRST 4000
/* One fork shows that the wheel has gone so far beyond the next edge of the other, which has shown none: that one has
 * lost count. So it has if it is so many edges behind. */
#define LOST_MM 4.0f
#define LOST_EDGES 3
/* The narrowest slot, 4 mm, goes by in 13 ms at 300 mm/s, which is faster than this car ever plans to be. */
#define LATE_S 0.012f
/* By so much may the discs and the gyro disagree within one move, in mm that one wheel goes further than the other. In
 * a turn the tyres scrub over the table: there the car may turn by as little as half of what its wheels suggest, or by
 * a third more. Straight on, with every part at an end of its range, 9 mm have been seen where nothing was lost. */
#define ASKEW_MM 14.0f
/* One gear may stick, two at once hardly do. If both wheels should have passed an edge for so long and neither has, the
 * sun has blinded the forks or somebody holds the car; to push harder and harder until STUCK_MS would be to race with
 * closed eyes. In 9800 moves of cars of all sorts both were late for 15 ms at most while they rolled, for 48 ms when
 * they started, and for 124 ms in the first move of a program, in which the gears are not known yet. */
#define BLIND_MS 70
#define BLIND_START_MS 110
#define BLIND_FIRST_MS 180
#define SLIPPED_MM 12.0f
#define LEAST_TURN 0.5f
#define MOST_TURN 1.33f

typedef enum { FINE, BY_KEY, EDGE, LIFTED, STUCK, CHARGING, EMPTY, SHAKEN, BROKEN, LOST, WRONG, ASKEW } reason;
static const char *const reasons[] = {"fine",
                                      "key",
                                      "edge of the table",
                                      "not on the table",
                                      "a wheel is held",
                                      "charger",
                                      "battery empty",
                                      "not still",
                                      "gyro does not answer",
                                      "lost count of a wheel",
                                      "turned the wrong way",
                                      "discs and gyro disagree, a wheel slips or a disc is loose"};

/* ------------------------------------------------------------------ talk, light, sound */

static buzzer_state sound;

static void say(const char *text) {
    hal_uart_puts(BOARD_SAY, text);
}

static void say_number(int32_t n) {
    char text[12], *at = text + sizeof text - 1;
    uint32_t rest = n < 0 ? 0u - (uint32_t)n : (uint32_t)n;
    *at = 0;
    do
        *--at = (char)('0' + rest % 10);
    while (rest /= 10);
    if (n < 0)
        *--at = '-';
    say(at);
}

/* Short ones: fifteen cars in one room. */
static const buzzer_note tune_ready[] = {{BUZZER_C(7), 30}, {BUZZER_G(7), 40}};
static const buzzer_note tune_done[] = {{BUZZER_C(7), 50}, {BUZZER_E(7), 50}, {BUZZER_G(7), 80}};
static const buzzer_note tune_bad[] = {{BUZZER_E(7), 60}, {0, 40}, {BUZZER_C(6), 120}};
static const buzzer_note tune_full[] = {{BUZZER_C(6), 40}, {0, 40}, {BUZZER_C(6), 40}};
static const buzzer_note tune_clear[] = {{BUZZER_G(7), 30}, {BUZZER_C(7), 30}};
static const buzzer_note tune_key[4][1] = {
    {{BUZZER_G(7), 30}}, {{BUZZER_C(7), 30}}, {{BUZZER_D(7), 30}}, {{BUZZER_E(7), 30}}};
/* CLEAR held while GO switches the car on: no sounds until it is off again. */
static bool quiet;
static void play(const buzzer_note *tune, int notes) {
    if (!quiet)
        buzzer_play(&sound, tune, notes);
}
#define PLAY(tune) play(tune, sizeof(tune) / sizeof((tune)[0]))

/* The four arrows, in this order everywhere. */
enum { UP, DOWN, LEFT, RIGHT, ARROWS };
static const char letters[ARROWS] = {'F', 'B', 'L', 'R'};

static void light(int arrow, bool on) {
    switch (arrow) {
    case UP:
        hal_pin_write(BOARD_L_UP, on);
        break;
    case DOWN:
        hal_pin_write(BOARD_L_DOWN, on);
        break;
    case LEFT:
        hal_pin_write(BOARD_L_LEFT, on);
        break;
    case RIGHT:
        hal_pin_write(BOARD_L_RIGHT, on);
        break;
    }
}

/* ------------------------------------------------------------------ the forks at the discs */

enum { LEFT_A, LEFT_B, RIGHT_A, RIGHT_B, FORKS };

/* A fork gives a current that goes up and down as slots and bars go by. An edge is where it has come half way back from
 * its last end, so that neither the light of the room nor the strength of the piece moves it. */
typedef struct {
    bool open;       /* a slot stands in its light */
    uint16_t end;    /* the brightest since a slot came, or the darkest since a bar came */
    uint16_t before; /* the end of the half before */
    uint16_t swing;  /* what lies between the two for this very piece; 0: nobody knows yet */
    bool sure;       /* that is from a whole slot and a whole bar */
    uint8_t seen;    /* edges since its light came on, up to 255 */
    uint8_t count;   /* edges in this move */
    int16_t index;   /* halves of a slot, forwards */
    bool placed;     /* `origin` is known */
    float origin;    /* mm of the wheel at its edge 0 */
    float wide;      /* mm by which a slot is longer than half at each end */
} fork;
static fork forks[FORKS];

/* Where a wheel is, reckoned from its volts and put right by each edge. */
typedef struct {
    float mm, mm_s;   /* of the tyre, forwards */
    float volts;      /* at its motor, forwards */
    float friction;   /* volts that its gear takes */
    float hold;       /* volts at which it lets go when it stands */
    float lag;        /* s in which it follows its volts */
    int way;          /* 1 or -1, where it turns to */
    float quiet;      /* s since its last edge */
    float missing;    /* s for which it should have moved and has not */
    bool edges, lost; /* there was one in this step; one does not fit */
} wheel;
static wheel wheels[2] = {{.friction = VOLTS_FRICTION, .hold = VOLTS_HOLD, .lag = ROLL_S, .way = 1},
                          {.friction = VOLTS_FRICTION, .hold = VOLTS_HOLD, .lag = ROLL_S, .way = 1}};

/* The first centimetres of a program, kept until it can be told how hard each gear turns: see place(). */
#define PAST 200
#define PAST_EDGES 14
#define KNOWN_BEFORE 2.0f /* mm2 for each V2, see fit() */
static struct {
    float volts[2][PAST]; /* of each beat, along the way of the wheel */
    struct {
        float beats;      /* when */
        float at;         /* mm of this edge from the edge 0 of its fork, with slots as wide as bars */
        int8_t fork, end; /* end: 1 the upper end of a slot, -1 the lower one */
    } edge[2][PAST_EDGES];
    int edges[2];
    int beats;
    bool on;
} past;

static bool forks_on;
static uint32_t forks_us;

static void forks_read(uint16_t to[FORKS]) {
    to[LEFT_A] = hal_adc_read(BOARD_LEFT_A);
    to[LEFT_B] = hal_adc_read(BOARD_LEFT_B);
    to[RIGHT_A] = hal_adc_read(BOARD_RIGHT_A);
    to[RIGHT_B] = hal_adc_read(BOARD_RIGHT_B);
}

/* True if an edge has just gone by. A wheel may stop at the very moment in which an edge has gone by, and turn back:
 * then the light comes back from half way only, which is no more than half a swing. So an edge is as well where the
 * light is back near the end that it came from. */
static bool fork_edge(fork *f, uint16_t now) {
    const uint16_t half = (f->swing ? f->swing : SWING_FIRST) / 2;
    if (f->open ? now > f->end : now < f->end)
        f->end = now;
    const int32_t back = f->open ? f->end - now : now - f->end,
                  gone = f->open ? f->end - f->before : f->before - f->end;
    const bool whole = back > half, returns = !whole && f->seen >= 2 && f->sure && gone * 5 > f->swing * 2 &&
                                              (gone - back) * 10 < f->swing * 3;
    if (!whole && !returns)
        return false;
    /* The first half was perhaps none: the light may have come on at its very end. */
    if (whole && (f->seen >= 2 || (f->seen && !f->sure)))
        f->swing = (uint16_t)(f->open ? f->end - f->before : f->before - f->end);
    if (f->seen >= 2)
        f->sure = true;
    if (f->seen < 255)
        f->seen++;
    if (whole)
        f->before = f->end;
    else { /* it has not seen the end at which it turned back */
        const int32_t end = f->open ? f->before + f->swing : f->before - f->swing;
        f->before = (uint16_t)(end < 0 ? 0 : end > 65535 ? 65535 : end);
    }
    f->end = now;
    f->open = !f->open;
    return true;
}

/* Where the next edge of a fork lies, in mm of the wheel. */
static float next_edge(const fork *f, int way) {
    const int index = way > 0 ? f->index + 1 : f->index;
    const int end = (way > 0) == !f->open ? -1 : 1;
    return f->origin + (float)index * HALF_MM + (float)end * f->wide;
}

/* The wheel goes by an edge: that tells where it is, and by that how fast it goes and how hard its gear turns. */
static void wheel_edge(wheel *w, int which, float beats) {
    fork *f = &forks[which];
    const int index = w->way > 0 ? ++f->index : f->index--;
    const int end = (w->way > 0) == f->open ? -1 : 1;
    const float at = (float)index * HALF_MM;
    const int side = which / 2;
    w->quiet = w->missing = 0;
    w->edges = true;
    if (++f->count >= forks[which ^ 1].count + LOST_EDGES)
        w->lost = true;
    if (past.on && past.edges[side] < PAST_EDGES && f->sure) {
        const int n = past.edges[side]++;
        past.edge[side][n].beats = beats;
        past.edge[side][n].at = at;
        past.edge[side][n].fork = (int8_t)which;
        past.edge[side][n].end = (int8_t)end;
    }
    if (!f->placed) {
        f->origin = w->mm - at - (float)end * f->wide;
        f->placed = true;
        return;
    }
    const float here = f->origin + at + (float)end * f->wide, off = here - w->mm;
    if (!past.on) {
        const fork *other = &forks[which ^ 1];
        if (other->placed && (here - next_edge(other, w->way)) * (float)w->way > LOST_MM)
            w->lost = true;
        w->friction = larger(0.1f, smaller(1.5f, w->friction - 0.024f * off * (float)w->way));
        f->wide = larger(-0.8f, smaller(0.8f, f->wide - 0.1f * off * (float)end));
    }
    w->mm += 0.8f * off;
    w->mm_s += 10 * off;
    if (w->mm_s * (float)w->way < 0)
        w->mm_s = 0;
}

/* What `volts` do to a wheel within a time, both along its way. One that stands wants `hold` before it lets go. */
static void roll(float *mm, float *mm_s, float volts, float friction, float hold, float lag, float seconds) {
    if (*mm_s == 0 && volts < hold)
        return;
    *mm_s += ((volts - friction) * (1 / VOLTS_PER_MM_S) - *mm_s) * (seconds / lag);
    if (*mm_s < 0)
        *mm_s = 0;
    *mm += *mm_s * seconds;
}

/* No further than a millimetre behind an edge that has not come. True if it should have been there. */
static bool hold_back(wheel *w, int side) {
    bool held = false;
    for (int i = 2 * side; i < 2 * side + 2; i++) {
        const fork *f = &forks[i];
        /* Before its first edge no more than a slot since the start. */
        const float most = f->placed ? next_edge(f, w->way) + 1.0f * (float)w->way : (HALF_MM + 1) * (float)w->way;
        if ((w->mm - most) * (float)w->way > 0)
            w->mm = most, held = true;
    }
    return held;
}

/* Once a millisecond while the car walks. If nobody has looked for so long that an edge may have gone by, nobody knows
 * where the wheels are. */
static void forks_look(float beats) {
    const uint32_t us = hal_micros();
    const float seconds = (float)(us - forks_us) * 1e-6f;
    uint16_t now[FORKS];
    forks_us = us;
    forks_read(now);
    if (seconds > LATE_S && (wheels[0].mm_s != 0 || wheels[1].mm_s != 0))
        wheels[0].lost = true;
    for (int side = 0; side < 2; side++) {
        wheel *w = &wheels[side];
        float gone = 0, fast = w->mm_s * (float)w->way;
        roll(&gone, &fast, w->volts * (float)w->way, w->friction, w->hold, w->lag, seconds);
        w->mm += gone * (float)w->way;
        w->mm_s = fast * (float)w->way;
        if (hold_back(w, side))
            w->missing += seconds;
        for (int i = 2 * side; i < 2 * side + 2; i++)
            if (fork_edge(&forks[i], now[i]))
                wheel_edge(w, i, beats);
    }
}

/* Where the wheels stood when a program began, nobody sees: only that a slot or a bar lay in each light, 5 mm long. But
 * how fast the first edges follow each other tells how hard the gear turns, and with that the way before the first of
 * them can be reckoned from the volts. A guess at the gear is good if each two edges of one kind come out one slot
 * apart.
 *
 * This is done while the car walks, and as long as it takes nobody looks at the forks. So the friction is not searched
 * for: with one lag the way of a wheel that has let go is a straight line in it, way = with_none - friction * less, and
 * what fits best follows from one round over the past. Up to version 3 159 guesses were tried, 6 ms for each wheel, and
 * anew in each beat if the other one was not ready: then nobody looked at the forks any more, and the car raced. */
static float past_way(float before, float after, int beat, float when) {
    return before + (after - before) * (when - (float)beat);
}

/* The friction that fits best if the wheel follows its volts within `lag`, and how badly even that fits. */
static float fit(int side, float lag, float *friction) {
    const int n = past.edges[side];
    const float dt = BEAT_MS * 1e-3f, unit = 1 / VOLTS_PER_MM_S;
    float with_none[PAST_EDGES], less[PAST_EDGES], x = 0, v = 0, less_x = 0, less_v = 0;
    int next = 0;
    bool goes = false;
    for (int beat = 0; beat < past.beats && next < n; beat++) {
        const float volts = past.volts[side][beat], x_before = x, less_before = less_x;
        goes |= volts >= wheels[side].hold;
        if (goes) {
            v += (volts * unit - v) * (dt / lag);
            less_v += (unit - less_v) * (dt / lag);
            x += v * dt;
            less_x += less_v * dt;
        }
        for (; next < n && past.edge[side][next].beats <= (float)(beat + 1); next++) {
            with_none[next] = past_way(x_before, x, beat, past.edge[side][next].beats);
            less[next] = past_way(less_before, less_x, beat, past.edge[side][next].beats);
        }
    }
    for (; next < n; next++)
        with_none[next] = x, less[next] = less_x;
    float ways = 0, both = 0, frictions = 0;
    for (int i = 0; i < n; i++)
        for (int k = i + 1; k < n; k++)
            if (past.edge[side][i].fork == past.edge[side][k].fork &&
                past.edge[side][i].end == past.edge[side][k].end) {
                const float way = with_none[k] - with_none[i] - fabsf(past.edge[side][k].at - past.edge[side][i].at);
                const float by = less[k] - less[i];
                ways += way * way;
                both += way * by;
                frictions += by * by;
            }
    /* What was known of this gear before counts as well: a volt off is as bad as a pair of edges that is some 1.4 mm
     * off. */
    const float before = wheels[side].friction;
    ways += KNOWN_BEFORE * before * before;
    both += KNOWN_BEFORE * before;
    frictions += KNOWN_BEFORE;
    *friction = larger(0.12f, smaller(1.6f, both / frictions));
    return ways - 2 * *friction * both + *friction * *friction * frictions;
}

/* Three edges of each fork, a slot and a bar, have to be known of a wheel. */
static bool enough(int side) {
    int count[2] = {0, 0};
    for (int i = 0; i < past.edges[side]; i++)
        count[past.edge[side][i].fork & 1]++;
    return count[0] >= 3 && count[1] >= 3;
}

static void place(int side) {
    const int n = past.edges[side];
    wheel *w = &wheels[side];
    static const float lags[] = {0.05f, 0.065f, 0.08f, 0.1f, 0.12f};
    float least = 1e9f, takes = w->friction;
    for (int i = 0; i < 5; i++) {
        float friction;
        const float wrong = fit(side, lags[i], &friction);
        if (wrong < least)
            least = wrong, takes = friction, w->lag = lags[i];
    }
    w->friction = takes;
    float mm[PAST_EDGES], x = 0, v = 0;
    int next = 0;
    for (int beat = 0; beat < past.beats; beat++) {
        const float before = x;
        roll(&x, &v, past.volts[side][beat], w->friction, x > 0 ? 0 : w->hold, w->lag, BEAT_MS * 1e-3f);
        for (; next < n && past.edge[side][next].beats <= (float)(beat + 1); next++)
            mm[next] = past_way(before, x, beat, past.edge[side][next].beats);
    }
    while (next < n)
        mm[next++] = x;
    for (int i = 0; i < 2; i++) {
        float sum[2] = {0, 0};
        int of[2] = {0, 0};
        for (int k = 0; k < n; k++) {
            if ((past.edge[side][k].fork & 1) != i)
                continue;
            const int upper = past.edge[side][k].end > 0;
            sum[upper] += mm[k] * (float)w->way - past.edge[side][k].at;
            of[upper]++;
        }
        fork *f = &forks[2 * side + i];
        const float low = sum[0] / (float)of[0], high = sum[1] / (float)of[1];
        f->origin = (low + high) / 2;
        f->wide = larger(-0.8f, smaller(0.8f, (high - low) / 2));
    }
    w->mm = x * (float)w->way;
    w->mm_s = v * (float)w->way;
}

/* Both wheels of a car that goes straight have gone equally far, but for what it has turned, and that the gyro knows.
 * If they have not, it is the one that has gone further that is wrong: it had not yet let go when it was thought to go.
 */
static void agree(float apart) {
    const float off = wheels[1].mm - wheels[0].mm - apart;
    const int far = off * (float)wheels[0].way > 0;
    const float by = far ? -off : off;
    wheels[far].mm += by;
    forks[2 * far].origin += by;
    forks[2 * far + 1].origin += by;
}

/* The car stands and a program begins: here is 0, and which slot lies where has to be found out again. */
static void wheels_zero(void) {
    for (int i = 0; i < FORKS; i++) {
        fork *f = &forks[i];
        f->index = 0;
        f->seen = 0;
        f->placed = false;
        f->wide = 0;
    }
    for (int i = 0; i < 2; i++) {
        wheels[i].mm = wheels[i].mm_s = wheels[i].volts = wheels[i].quiet = 0;
        wheels[i].lost = false;
    }
    past.on = true;
    past.beats = past.edges[0] = past.edges[1] = 0;
}

/* The light of the forks. With it comes the question what stands in it now, a slot or a bar. */
static void forks_light(bool on) {
    if (on) {
        uint16_t dark[FORKS], lit[FORKS];
        forks_read(dark);
        hal_pin_write(BOARD_FORKLIGHT, true);
        hal_sleep_ms(3);
        forks_read(lit);
        for (int i = 0; i < FORKS; i++) {
            const int swing = forks[i].swing ? forks[i].swing : SWING_FIRST;
            forks[i].open = lit[i] - dark[i] > swing / 2;
            forks[i].end = lit[i];
            forks[i].seen = 0;
        }
        forks_us = hal_micros();
    } else
        hal_pin_write(BOARD_FORKLIGHT, false);
    forks_on = on;
}

/* ------------------------------------------------------------------ the eyes that look for the table */

static uint16_t eye_floor[4];  /* below this an eye sees no table */
static uint16_t eye_level[4];  /* what its light added last */
static uint8_t eye_missing[4]; /* so many looks in a row without a table */
static bool eyes_on, eyes_lit;
static uint16_t cell_half, supply_mv = 3300;

static void look(uint16_t at[4]) {
    at[0] = hal_adc_read(BOARD_EYE_FL);
    at[1] = hal_adc_read(BOARD_EYE_FR);
    at[2] = hal_adc_read(BOARD_EYE_RL);
    at[3] = hal_adc_read(BOARD_EYE_RR);
}

/* Each beat: 4 ms with their light, 4 ms without, so that the sun on the floor is not taken for a table. */
static void eyes_look(void) {
    static uint16_t lit[4];
    if (eyes_lit) {
        look(lit);
        hal_pin_write(BOARD_EYELIGHT, false);
    } else {
        uint16_t dark[4];
        look(dark);
        hal_pin_write(BOARD_EYELIGHT, true);
        for (int i = 0; i < 4; i++) {
            const uint16_t level = lit[i] > dark[i] ? (uint16_t)(lit[i] - dark[i]) : 0;
            eye_level[i] = level;
            if (level >= eye_floor[i])
                eye_missing[i] = 0;
            else if (eye_missing[i] < 255)
                eye_missing[i]++;
            lit[i] = 0;
        }
    }
    eyes_lit = !eyes_lit;
}

static void eyes(bool on) {
    if (on && !eyes_on) {
        for (int i = 0; i < 4; i++) {
            eye_floor[i] = EYE_LEAST;
            eye_missing[i] = 255;
        }
        eyes_lit = false;
    }
    eyes_on = on;
    if (!on)
        hal_pin_write(BOARD_EYELIGHT, false);
}

/* An eye that has seen no table twice, 16 ms or 2 mm, has seen none. */
static bool all_see(void) {
    for (int i = 0; i < 4; i++)
        if (eye_missing[i] >= 2)
            return false;
    return true;
}

/* ------------------------------------------------------------------ the gyro, LSM6DS3TR-C over SPI */

static uint8_t gyro_get(uint8_t from, uint8_t *to, size_t n) {
    uint8_t out[9] = {(uint8_t)(0x80 | from)}, in[9];
    hal_spi_exchange(BOARD_GYRO, BOARD_GYRO_CS, out, in, n + 1);
    for (size_t i = 0; i < n; i++)
        to[i] = in[i + 1];
    return to[0];
}
static void gyro_put(uint8_t at, uint8_t value) {
    const uint8_t out[2] = {at, value};
    hal_spi_exchange(BOARD_GYRO, BOARD_GYRO_CS, out, NULL, 2);
}
/* 500 degrees/s at 17.5 mdps a step, 2 g at 0.061 mg a step, 416 samples a second. */
static bool gyro_start(void) {
    uint8_t who = 0;
    hal_pin_mode(BOARD_GYRO_CS, HAL_OUT);
    hal_pin_write(BOARD_GYRO_CS, true);
    if (hal_spi_init(BOARD_GYRO, 4000000, 3) != HAL_OK)
        return false;
    hal_sleep_ms(20);     /* it reads its own settings for 15 ms */
    gyro_put(0x13, 0x04); /* no I2C */
    gyro_put(0x12, 0x44); /* both bytes of a sample belong together, addresses count on */
    gyro_put(0x10, 0x60);
    gyro_put(0x11, 0x64);
    hal_sleep_ms(80);
    return gyro_get(0x0f, &who, 1) == 0x6a;
}
/* False if nobody answers: then the bus shows zeros or ones only, and gravity is nowhere. */
static bool gyro_read(float *turn, float felt[3]) {
    uint8_t in[8], all = 0xff, any = 0; /* the turn about z, then the acceleration along x, y and z */
    gyro_get(0x26, in, sizeof in);
    for (size_t i = 2; i < sizeof in; i++)
        all &= in[i], any |= in[i];
    if (all == 0xff || any == 0)
        return false;
    *turn = (float)(int16_t)(in[0] | in[1] << 8) * 17.5e-3f;
    for (int i = 0; i < 3; i++)
        felt[i] = (float)(int16_t)(in[2 + 2 * i] | in[3 + 2 * i] << 8) * 0.061e-3f;
    return true;
}

/* ------------------------------------------------------------------ the beat */

enum { KEY_GO = ARROWS, KEY_CLEAR };
static button_state key_go, key_clear, keys[ARROWS];
static bool go_news, clear_news, arrow_news[ARROWS];
/* A press that doze() has counted the button library tells once more, when it has seen the key down for 20 ms. */
static int dozed = -1;
static uint32_t dozed_at;
static bool pressed(button_state *b, int key) {
    return button_pressed(b) && !(key == dozed && hal_millis() - dozed_at < 60);
}
static float cell_mv = 3700;

static bool gyro_works, gyro_turn, sensing; /* it is asked only while the car walks or is about to */
static uint8_t gyro_silent;                 /* failed readings in a row */
static float turning;                       /* degrees a second to the left, without its offset */
static float raw_turning, turn_offset;
static float heading;        /* degrees to the left since GO */
static float gyro_scale = 1; /* what calibrate() has found for this very chip */
/* Where gravity goes, in g along the board and across it. Bumps are taken out by a mean over some 80 ms. */
static float lean[2], upright = 1;
static float
    stand[2]; /* the same while it stands and waits: it rests on its wheels and the rear foot, some 3 degrees back */
#define TILTED 0.17f /* 10 degrees: a wheel hangs over the edge */
static uint32_t beat_due, last_us;

/* Behind its divider the cell is measured against the 3.3 V. Those sink with an empty cell, 0.1 V below it, so that the
 * ratio stays the same: they have to be measured as well. */
static float cell_now(void) {
    return (float)cell_half * (float)supply_mv * (2.0f / 65536.0f);
}

/* Sleeps until the next beat is due and does what has to go on whatever the car does. Seconds since the last one. The
 * forks are looked at once a millisecond, and at once if the beat is already due: however long somebody has computed,
 * no beat goes by without a look. */
static float beat(void) {
    uint32_t now = hal_millis(), looked = now - 1;
    for (;;) {
        if (forks_on && now != looked) {
            looked = now;
            forks_look((float)past.beats + (float)(BEAT_MS + (int32_t)(now - beat_due)) * (1.0f / BEAT_MS));
        }
        if ((int32_t)(now - beat_due) >= 0)
            break;
        hal_idle();
        now = hal_millis();
    }
    beat_due += BEAT_MS;
    if ((int32_t)(hal_millis() - beat_due) > 50)
        beat_due = hal_millis();
    hal_watchdog_feed();
    const uint32_t us = hal_micros();
    const float seconds = (float)(us - last_us) * 1e-6f;
    last_us = us;

    if (eyes_on)
        eyes_look();
    static uint8_t rests;
    rests++;
    if (rests % (eyes_on ? 2 : 4) == 0)
        cell_half = hal_adc_read(BOARD_CELL);
    if (rests % 64 == 1)
        supply_mv = (uint16_t)hal_supply_mv();

    static float since;
    since += seconds;
    if (gyro_works && sensing && (gyro_turn = !gyro_turn)) { /* every other beat, 125 times a second */
        float felt[3];
        if (gyro_read(&raw_turning, felt)) {
            gyro_silent = 0;
            upright += (felt[2] - upright) * 0.12f;
            for (int i = 0; i < 2; i++)
                lean[i] += (felt[i] - lean[i]) * 0.1f;
        } else if (gyro_silent < 255)
            gyro_silent++;
        turning = raw_turning - turn_offset;
        heading += turning * gyro_scale * since;
        since = 0;
    }

    cell_mv += (cell_now() - cell_mv) * 0.05f;

    if (pressed(&key_go, KEY_GO))
        go_news = true;
    if (pressed(&key_clear, KEY_CLEAR))
        clear_news = true;
    for (int i = 0; i < ARROWS; i++)
        if (pressed(&keys[i], i))
            arrow_news[i] = true;
    buzzer_update(&sound);
    return seconds;
}

static void sense(bool on) {
    sensing = on;
    gyro_turn = false;
    gyro_silent = 0;
    lean[0] = lean[1] = stand[0] = stand[1] = 0;
    upright = 1;
}

static bool charger(void) {
    return hal_pin_read(BOARD_CHARGER);
}

/* ------------------------------------------------------------------ motors */

/* While the bridge does not drive it shorts the motor, so that the mean voltage is what was asked for. */
static void bridge(hal_pwm forward, hal_pwm back, float volts) {
    float most = cell_mv * 1e-3f, share = volts / (most > 2.5f ? most : 2.5f);
    if (share > 1)
        share = 1;
    if (share < -1)
        share = -1;
    uint32_t off = 1000 - (uint32_t)(fabsf(share) * 1000);
    hal_pwm_set(forward, PWM_HERTZ, share >= 0 ? 1000 : off);
    hal_pwm_set(back, PWM_HERTZ, share >= 0 ? off : 1000);
}

static bool swapped[2]; /* a motor whose wires sit in each other's holes, as test_wheels() has found out */

/* While a charger is there the bridges stay asleep. q_no on the board sees to that as well, whatever happens here. */
static void motors(float left, float right) {
    bridge(BOARD_LEFT_FWD, BOARD_LEFT_REV, swapped[0] ? -left : left);
    bridge(BOARD_RIGHT_FWD, BOARD_RIGHT_REV, swapped[1] ? -right : right);
    hal_pin_write(BOARD_MOTORS, !charger());
    wheels[0].volts = left;
    wheels[1].volts = right;
}

static void motors_off(void) {
    hal_pin_write(BOARD_MOTORS, false);
    wheels[0].volts = wheels[1].volts = 0;
    hal_pwm_set(BOARD_LEFT_FWD, 0, 0);
    hal_pwm_set(BOARD_LEFT_REV, 0, 0);
    hal_pwm_set(BOARD_RIGHT_FWD, 0, 0);
    hal_pwm_set(BOARD_RIGHT_REV, 0, 0);
}

/* Both shorted, until the car stands. */
static void brake(uint32_t ms) {
    for (uint32_t t = 0; t < ms; t += BEAT_MS) {
        motors(0, 0);
        beat();
    }
    motors_off();
}

/* ------------------------------------------------------------------ walking */

static float gone(void) { /* mm, the mean of both tyres */
    return (wheels[0].mm + wheels[1].mm) / 2;
}

static bool tilted(void) {
    const float along = lean[0] - stand[0], across = lean[1] - stand[1];
    return upright < 0.75f || along * along + across * across > TILTED * TILTED;
}

/* What ends a program at once. */
static reason trouble(void) {
    if (charger())
        return CHARGING;
    if (tilted())
        return LIFTED;
    if (!all_see()) {
        int missing = 0;
        for (int i = 0; i < 4; i++)
            missing += eye_missing[i] >= 2;
        return missing > 2 ? LIFTED : EDGE;
    }
    if (gyro_silent >= 5)
        return BROKEN;
    if (cell_mv < CELL_EMPTY_MV)
        return EMPTY;
    if (go_news || clear_news)
        return BY_KEY;
    return FINE;
}

/* Where a move of this length is after t seconds: it speeds up, goes on, slows down and goes the last bit, and further,
 * at `last`. */
static float profile(float t, float length, float fastest, float up, float last, float *speed) {
    const float rise = fastest / up, fall = (fastest - last) / up;
    const float even = (length - LAST_LONG - 0.5f * fastest * rise - 0.5f * (fastest + last) * fall) / fastest;
    if (t <= 0)
        return *speed = 0, 0;
    if (t < rise)
        return *speed = up * t, 0.5f * up * t * t;
    if (t < rise + even)
        return *speed = fastest, fastest * (t - 0.5f * rise);
    const float slower = t - rise - even, left = length - LAST_LONG;
    if (slower < fall)
        return *speed = fastest - up * slower,
               left - (0.5f * (fastest + last) * fall - fastest * slower + 0.5f * up * slower * slower);
    return *speed = last, left + last * (slower - fall);
}

static float limit(float x, float most) {
    return x > most ? most : x < -most ? -most : x;
}

/* Before a program each wheel in turn is driven harder and harder until the gyro feels that it lets go, and the car has
 * turned by a tenth of a degree. So hard does that gear hold today, warm or cold, and with a little more both start at
 * once and at a time that is known. One that does not let go with all that the cell has is held. */
static reason feel_gears(int arrow) {
    const bool turn = arrow == LEFT || arrow == RIGHT;
    const float way = arrow == UP || arrow == LEFT ? 1 : -1;
    for (int i = 0; i < 2; i++) {
        const float before = heading, along = turn && !i ? -way : way;
        float t = 0, volts;
        do {
            volts = 0.25f + 4 * t + 20 * t * t;
            motors(i ? 0 : along * volts, i ? along * volts : 0);
            t += beat();
            const reason why = trouble();
            if (why != FINE)
                return why;
            if (t > FEEL_S)
                return STUCK;
        } while (fabsf(heading - before) < 0.1f);
        wheels[i].hold = smaller(volts, 3.2f);
        brake(40);
    }
    return FINE;
}

/* Where the car should be, in mm along its path and in degrees; errors never add up from step to step. */
static float goal_mm, goal_deg;
/* What the discs and the gyro have disagreed in the last straight steps, mm; of each step half is forgotten with the
 * next. A disc that slips by a tenth on its shaft gives 10 mm in each, tyres that differ by a millimetre 1.5 mm. */
static float askew;
/* So much further than on a table that grips do the wheels go in a turn, as the last turns have shown. */
static float stretch = 1;

static reason walk(int arrow) {
    const bool turn = arrow == LEFT || arrow == RIGHT;
    const float way = arrow == UP || arrow == LEFT ? 1 : -1;
    const float length = turn ? TURN_DEG : STEP_MM, fastest = turn ? 110 : 130, up = 260,
                last = turn ? LAST_DEG_S : LAST_MM_S;
    const float from_mm = goal_mm, from_deg = goal_deg, heading_before = heading;
    const float apart_before = wheels[1].mm - wheels[0].mm;
    const int ways[2] = {turn ? (int)-way : (int)way, (int)way};
    float t = 0, sum_mm = 0, sum_deg = 0, behind = 0, blind = 0;

    if (turn)
        goal_deg += way * length;
    else
        goal_mm += way * length;
    for (int i = 0; i < 2; i++) {
        wheels[i].quiet = wheels[i].missing = 0;
        wheels[i].edges = false;
        wheels[i].way = ways[i];
        forks[2 * i].count = forks[2 * i + 1].count = 0;
        if (past.on)
            past.volts[i][past.beats] = 0;
    }
    for (;;) {
        const float dt = beat();
        reason why = trouble();
        if (why != FINE)
            return why;
        /* The plan waits for a car that comes after it: a gear that turns hard starts late, and to catch up it would
         * have to race. And it hurries after one that has started with a jump. */
        t += dt * (behind > 0.5f ? larger(0, 1.5f - behind) : behind < 0 ? 1 - 2 * behind : 1);
        if (past.on) {
            past.beats++;
            /* The wheels of a turn go equally far: when both have shown enough, both are placed. */
            const bool known = enough(0) && enough(1);
            if (known)
                place(0), place(1);
            if (known || past.beats == PAST - 1) {
                past.on = false;
                if (!turn)
                    agree(2 * MM_PER_DEG * heading);
            }
        }
        float speed, at = profile(t, length, fastest, up, last, &speed);
        const float mm = from_mm + (turn ? 0 : way * at), deg = from_deg + (turn ? way * at : 0);
        const float mm_s = turn ? 0 : way * speed, deg_s = turn ? way * speed : 0;
        const float off_mm = mm - gone(), off_deg = deg - heading;
        behind = way * (turn ? off_deg * MM_PER_DEG : off_mm) * (1 / 5.0f);

        /* What is left when the motors are shorted now: the car goes on for some milliseconds. */
        const float rolls = way * (wheels[0].mm_s + wheels[1].mm_s) / 2;
        if (turn ? way * (goal_deg - heading) <= 0.007f * way * turning : way * (goal_mm - gone()) <= 0.012f * rolls) {
            const float went = wheels[1].mm - wheels[0].mm - apart_before,
                        turned = 2 * MM_PER_DEG * (heading - heading_before);
            if (turn)
                stretch = larger(0.8f, smaller(2, 0.5f * stretch + 0.5f * fabsf(went) / fabsf(turned)));
            else if (!past.on)
                askew = 0.5f * (askew + went - turned);
            return FINE;
        }

        /* What moves the middle of the car, and what turns it; and to each wheel what its gear takes. */
        sum_mm = limit(sum_mm + off_mm * dt, 2);
        sum_deg = limit(sum_deg + off_deg * dt, 2);
        const float ahead = 0.10f * off_mm + 0.40f * sum_mm,
                    around = 0.14f * off_deg + 0.5f * sum_deg - 0.004f * (turning - deg_s);
        const float apart_s = MM_PER_DEG * stretch * deg_s;
        const float plan[2] = {mm_s - apart_s, mm_s + apart_s};
        /* In a turn the gyro feels at once that both wheels stand. */
        const bool stands = turn && fabsf(deg_s) > 8 && fabsf(turning) < 4;
        float volts[2];
        for (int i = 0; i < 2; i++) {
            wheel *w = &wheels[i];
            if (stands)
                w->missing += dt;
            float gear = w->friction + PUSH_PER_S * w->missing;
            if (forks[2 * i].count + forks[2 * i + 1].count < 2)
                gear = larger(gear, w->hold + START_PER_S * w->quiet);
            volts[i] = VOLTS_PER_MM_S * plan[i] + ahead + (i ? around : -around) + gear * (float)ways[i];
            volts[i] = limit(volts[i], 3.6f);
            if (volts[i] * (float)ways[i] < 0)
                volts[i] = 0; /* no wheel turns back within a move */
        }
        motors(volts[0], volts[1]);
        blind = wheels[0].missing > 0 && wheels[1].missing > 0 && !stands ? blind + dt : 0;
        const bool rolls_on = wheels[0].edges && wheels[1].edges;
        if (blind * 1000 > (past.on ? BLIND_FIRST_MS : rolls_on ? BLIND_MS : BLIND_START_MS))
            return turn && fabsf(turning) < 0.6f * fabsf(deg_s)
                       ? STUCK
                       : LOST; /* in a turn the gyro tells a hand from the sun */

        for (int i = 0; i < 2; i++) {
            wheel *w = &wheels[i];
            if (past.on)
                past.volts[i][past.beats] = volts[i] * (float)w->way;
            if (w->lost)
                return LOST;
            /* A wheel that is driven and does not turn is held by somebody. */
            if (fabsf(volts[i]) > 0.15f)
                w->quiet += dt;
            if (w->quiet * 1000 > STUCK_MS)
                return STUCK;
        }
        if (fabsf(off_deg) > 15)
            return wheels[0].edges && wheels[1].edges ? WRONG : STUCK;
        /* In a turn the middle moves only if one wheel is held; straight on a car that is too far ahead has not been
         * held by anybody. */
        if (fabsf(off_mm) > 15)
            return turn || way * off_mm > 0 ? STUCK : LOST;
        /* The discs count what the wheels do, the gyro feels what the car does. */
        if (!past.on) {
            const float apart = wheels[1].mm - wheels[0].mm - apart_before,
                        felt = 2 * MM_PER_DEG * (heading - heading_before);
            if (turn ? fabsf(felt) < LEAST_TURN * fabsf(apart) - SLIPPED_MM ||
                           fabsf(felt) > MOST_TURN * fabsf(apart) + SLIPPED_MM
                     : fabsf(askew + apart - felt) > ASKEW_MM)
                return ASKEW;
        }
    }
}

/* The car stands: what the gyro says now is its offset. False if somebody moves it. */
static bool settle(uint32_t ms, float share) {
    float sum = 0, least = 1e9f, most = -1e9f;
    float before = heading;
    int n = 0;
    for (uint32_t t = 0; t < ms; t += BEAT_MS) {
        beat();
        sum += raw_turning;
        n++;
        least = smaller(least, raw_turning);
        most = larger(most, raw_turning);
    }
    if (most - least > 2.0f)
        return false;
    float offset = sum / (float)n;
    turn_offset += (offset - turn_offset) * share;
    turning = raw_turning - turn_offset;
    heading = before; /* it stood */
    return true;
}

static uint8_t program[MOST_STEPS];
static int steps;
static bool puzzled; /* it does not know where it is: its red light flashes */

static void stop_words(reason why, int done) {
    say("stop ");
    say_number(done);
    say(": ");
    say(reasons[why]);
    say("\n");
    hal_pin_write(BOARD_L_BAD, true);
    PLAY(tune_bad);
}

static reason ready_to_walk(void) {
    if (!gyro_works)
        return BROKEN;
    if (charger())
        return CHARGING;
    if (cell_mv < CELL_LOW_MV)
        return EMPTY;
    return FINE;
}

static void run(void) {
    hal_pin_write(BOARD_L_BAD, false);
    puzzled = false;
    reason why = ready_to_walk();
    int done = 0;
    if (why == FINE) {
        eyes(true);
        forks_light(true);
        sense(true);
        bool still = settle(THINK_MS, 1);
        for (int i = 0; !still && i < 4; i++)
            still = settle(THINK_MS, 1);
        if (!still)
            why = SHAKEN;
        else if (tilted() || !all_see())
            why = LIFTED;
        stand[0] = lean[0];
        stand[1] = lean[1];
    }
    if (why == FINE) {
        for (int i = 0; i < 4; i++) {
            uint16_t quarter = eye_level[i] / 4;
            eye_floor[i] = quarter > EYE_LEAST ? quarter : EYE_LEAST;
        }
        go_news = clear_news = false;
        say("go ");
        say_number(steps);
        say("\n");
        why = feel_gears(program[0]);
        wheels_zero();
        goal_mm = goal_deg = heading = askew = 0;
        while (why == FINE && done < steps) {
            const int arrow = program[done];
            light(arrow, true);
            why = walk(arrow);
            if (why == STUCK)
                motors_off(); /* a finger is there */
            else
                brake(120);
            light(arrow, false);
            /* A wheel whose disc has stopped at the very end of a turn has been pushed too hard. */
            if (why == FINE && fabsf(goal_deg - heading) > 2.5f)
                why = LOST;
            if (why != FINE)
                break;
            if (++done < steps)
                settle(REST_MS, 0.5f);
            if (go_news || clear_news)
                why = BY_KEY;
        }
        motors_off();
    }
    eyes(false);
    forks_light(false);
    sense(false);
    go_news = clear_news = false;
    puzzled = why == LOST || why == WRONG || why == ASKEW;
    if (why == FINE) {
        say("done ");
        say_number(done);
        say("\n");
        PLAY(tune_done);
    } else
        stop_words(why, done);
}

/* ------------------------------------------------------------------ the gyro of this very car */

/* A gyro may be 1 % off, 0.9 degrees in a right angle. A teacher takes that out once: LEFT and RIGHT together for two
 * seconds, then five whole turns to the left by hand, beginning and ending along a ruler, then GO. */
#define CAL_TURNS 5
typedef struct {
    uint32_t mark;
    float scale;
    uint32_t swapped;           /* bit 0: the left motor, bit 1: the right one */
    float hold[2], friction[2]; /* volts of both gears, see test_wheels() */
} settings;
#define SETTINGS_MARK 0x54555256u

static float measured[2][2] = {{VOLTS_HOLD, VOLTS_FRICTION}, {VOLTS_HOLD, VOLTS_FRICTION}};

static void recall(void) {
    settings kept;
    if (hal_store_read(&kept, sizeof kept) != HAL_OK || kept.mark != SETTINGS_MARK)
        return;
    if (kept.scale > 0.96f && kept.scale < 1.04f)
        gyro_scale = kept.scale;
    swapped[0] = kept.swapped & 1;
    swapped[1] = kept.swapped >> 1 & 1;
    for (int i = 0; i < 2; i++) {
        measured[i][0] = wheels[i].hold = larger(0.1f, smaller(3.3f, kept.hold[i]));
        measured[i][1] = wheels[i].friction = larger(0.1f, smaller(1.5f, kept.friction[i]));
    }
}

static bool keep(void) {
    const settings kept = {SETTINGS_MARK,
                           gyro_scale,
                           (uint32_t)swapped[0] | (uint32_t)swapped[1] << 1,
                           {measured[0][0], measured[1][0]},
                           {measured[0][1], measured[1][1]}};
    return hal_store_write(&kept, sizeof kept) == HAL_OK;
}

static void calibrate(void) {
    say("turn it 5 times to the left, then GO\n");
    light(LEFT, true);
    light(RIGHT, true);
    PLAY(tune_ready);
    while (button_held(&keys[LEFT]) || button_held(&keys[RIGHT]))
        beat();
    sense(true);
    bool good = settle(THINK_MS, 1) || settle(THINK_MS, 1) || settle(THINK_MS, 1);
    const float before = gyro_scale;
    gyro_scale = 1;
    heading = 0;
    go_news = clear_news = false;
    for (uint32_t t = 0; good && !go_news; t += BEAT_MS) {
        beat();
        if (clear_news || t > 120000)
            good = false;
    }
    const float scale = 360.0f * CAL_TURNS / heading;
    if (good && heading > 360 && scale > 0.96f && scale < 1.04f) {
        gyro_scale = scale;
        good = keep();
    } else {
        gyro_scale = before;
        good = false;
    }
    sense(false);
    light(LEFT, false);
    light(RIGHT, false);
    if (good) {
        say("gyro scale 1/1000: ");
        say_number((int32_t)(gyro_scale * 1000 + 0.5f));
        say("\n");
        PLAY(tune_done);
    } else {
        say("not calibrated\n");
        PLAY(tune_bad);
    }
    go_news = clear_news = false;
}

/* ------------------------------------------------------------------ the first time that a car stands on the table */

/* FORWARD and BACK together for two seconds: each wheel turns by some 4 cm, one after the other, and back again. The
 * volts go up from nothing, and the gyro feels when the wheel lets go: so hard does its gear hold at rest. How fast the
 * slots follow each other then says what it takes while it turns. Both numbers are kept in the chip, and with the
 * second the first centimetres of every program are driven right. The gyro also says which way the car went round, so
 * the wires of a motor may sit in either hole; and each fork has to see the slots. Nobody's finger is pushed longer
 * than on a walk. */
#define TEST_EDGES 8
#define TEST_PER_S 8.0f /* volts more each second */
#define TEST_MOST 3.6f  /* a gear that holds against that is too tight, or a hand holds the wheel */

/* Turns one wheel. Degrees that the car went round, or 0 if it did not work. */
static float test_wheel(int side, float way, reason *why, float *hold, float *takes) {
    const fork *a = &forks[2 * side], *b = &forks[2 * side + 1];
    wheel *w = &wheels[side];
    const float before = heading;
    float volts = 0.2f, t = 0, from = 0, to = 0;
    bool loose = false;
    forks[2 * side].seen = forks[2 * side + 1].seen = 0;
    w->quiet = 0;
    while ((*why = trouble()) == FINE && (a->seen < TEST_EDGES || b->seen < TEST_EDGES)) {
        if (a->seen > b->seen + 2 || b->seen > a->seen + 2)
            *why = LOST;
        else if (loose ? w->quiet * 1000 > STUCK_MS : volts > TEST_MOST)
            *why = STUCK;
        if (*why != FINE)
            break;
        if (!loose && (fabsf(turning) > 3 || a->seen || b->seen)) {
            loose = true;
            *hold = volts;
            volts += 0.3f;
            w->quiet = 0;
        }
        if (from == 0 && a->seen == 4)
            from = t;
        if (to == 0 && a->seen == 8)
            to = t;
        motors(side ? 0 : way * volts, side ? way * volts : 0);
        const float dt = beat();
        t += dt;
        w->quiet += dt;
        if (!loose)
            volts += TEST_PER_S * dt;
    }
    if (to == 0)
        to = t;
    if (*why == FINE && to > from)
        *takes = larger(0.1f, volts - VOLTS_PER_MM_S * 4 * HALF_MM / (to - from));
    if (*why == STUCK)
        motors_off();
    else
        brake(120);
    return heading - before;
}

/* The left arrow, then the right one: as many flashes as the gear holds half volts. 1 to 3 are usual, 6 is as much as
 * has been tried. */
static void show_gears(void) {
    for (int i = 0; i < 2; i++) {
        say(i ? "right gear holds " : "left gear holds ");
        say_number((int32_t)(measured[i][0] * 1000 + 0.5f));
        say(" mV, takes ");
        say_number((int32_t)(measured[i][1] * 1000 + 0.5f));
        say("\n");
        for (int n = 0; (float)n < measured[i][0] * 2; n++)
            for (int k = 0; k < 120; k++) {
                light(i ? RIGHT : LEFT, k < 60);
                beat();
            }
        for (int k = 0; k < 150; k++)
            beat();
    }
}

static void test_wheels(void) {
    say("wheel test\n");
    light(UP, true);
    light(DOWN, true);
    while (button_held(&keys[UP]) || button_held(&keys[DOWN]))
        beat();
    hal_pin_write(BOARD_L_BAD, false);
    reason why = ready_to_walk();
    bool turned[2] = {false, false};
    float hold[2][2] = {{0}}, takes[2][2] = {{0}};
    if (why == FINE) {
        eyes(true);
        forks_light(true);
        sense(true);
        const bool still = settle(THINK_MS, 1) || settle(THINK_MS, 1) || settle(THINK_MS, 1);
        go_news = clear_news = false;
        if (!still)
            why = SHAKEN;
        for (int side = 0; side < 2 && why == FINE; side++) {
            const float went = test_wheel(side, 1, &why, &hold[side][0], &takes[side][0]);
            /* The left wheel goes ahead: the car turns to the right. */
            if (why == FINE && fabsf(went) < 5)
                why = STUCK;
            if (why != FINE)
                break;
            turned[side] = (went > 0) != (side == 1);
            settle(REST_MS, 0);
            test_wheel(side, -1, &why, &hold[side][1], &takes[side][1]);
            settle(REST_MS, 0);
        }
        motors_off();
        eyes(false);
        forks_light(false);
        sense(false);
    }
    light(UP, false);
    light(DOWN, false);
    if (why == FINE) {
        for (int i = 0; i < 2; i++) {
            say(i ? "right motor " : "left motor ");
            say(turned[i] ? "turned round\n" : "fine\n");
            if (turned[i])
                swapped[i] = !swapped[i];
            measured[i][0] = wheels[i].hold = larger(hold[i][0], hold[i][1]);
            measured[i][1] = wheels[i].friction = (takes[i][0] + takes[i][1]) / 2;
        }
        keep();
        PLAY(tune_done);
        show_gears();
    } else
        stop_words(why, 0);
    go_news = clear_news = false;
}

/* ------------------------------------------------------------------ */

static void forget_keys(void) {
    go_news = clear_news = false;
    for (int i = 0; i < ARROWS; i++)
        arrow_news[i] = false;
}

/* The key that is down now: an arrow, KEY_GO, KEY_CLEAR, or -1. */
static int key_down(void) {
    static const hal_pin arrows[ARROWS] = {BOARD_K_UP, BOARD_K_DOWN, BOARD_K_LEFT, BOARD_K_RIGHT};
    for (int i = 0; i < ARROWS; i++)
        if (!hal_pin_read(arrows[i]))
            return i;
    return hal_pin_read(BOARD_GO) ? KEY_GO : !hal_pin_read(BOARD_K_CLEAR) ? KEY_CLEAR : -1;
}

/* A key that is down when this is called has done its work: it counts again only when it has been let go. */
static void keys_start(void) {
    button_init(&key_go, BOARD_GO, HAL_IN_PULLDOWN);
    hal_pin_mode(BOARD_GO, HAL_IN); /* its divider is on the board, a second pull-down would halve the level */
    button_init(&key_clear, BOARD_K_CLEAR, HAL_IN_PULLUP);
    button_init(&keys[UP], BOARD_K_UP, HAL_IN_PULLUP);
    button_init(&keys[DOWN], BOARD_K_DOWN, HAL_IN_PULLUP);
    button_init(&keys[LEFT], BOARD_K_LEFT, HAL_IN_PULLUP);
    button_init(&keys[RIGHT], BOARD_K_RIGHT, HAL_IN_PULLUP);
}

/* A key is down, and 5 ms later still: that is a finger and no spark. */
static int finger(void) {
    const int key = key_down();
    if (key < 0)
        return -1;
    hal_sleep_ms(5);
    return key_down() == key ? key : -1;
}

/* Nobody does anything: the controller sleeps from one look at the keys to the next. What the lamps show stays. A key
 * that is found down counts at once: beat() would have to see it for another 20 ms, and a quick tap is over by then. */
static void doze(uint32_t until) {
    const bool charging = charger();
    int key;
    while ((key = finger()) < 0 && charger() == charging && (int32_t)(hal_millis() - until) < 0) {
        hal_watchdog_feed();
        hal_sleep_deep(LOOK_MS);
    }
    beat_due = hal_millis();
    last_us = hal_micros();
    if (key < 0)
        return;
    dozed = key;
    dozed_at = beat_due;
    if (key == KEY_GO)
        go_news = true;
    else if (key == KEY_CLEAR)
        clear_news = true;
    else
        arrow_news[key] = true;
}

/* Lets the regulator go, and with that everything is dark. It stays on while a charger is there: then the controller
 * sleeps, so that a cell too cold to be charged does not run empty at the charger. The next key wakes it up, and
 * pulling the charger out switches it off, unless steps wait to be walked: then it wakes up and still has them. It
 * stays on while a finger is on GO as well, until that leaves. */
static void switch_off(void) {
    say("off\n");
    motors_off();
    puzzled = false;
    hal_pin_write(BOARD_L_BAD, false);
    if (gyro_works) { /* that chip takes a milliampere */
        gyro_put(0x10, 0);
        gyro_put(0x11, 0);
    }
    for (int i = 0; i < 25; i++)
        beat(); /* the text goes out, the finger goes away */
    const bool steps_wait = steps > 0 && charger();
    hal_pin_write(BOARD_HOLD, steps_wait);
    hal_pin_wakes(BOARD_GO,
                  true); /* two of the arrows share a wake-up line with the other two, so they are looked at */
    const uint32_t since = hal_millis();
    int key = -1;
    for (bool let_go = false; !(steps_wait && !charger());) {
        hal_watchdog_feed();
        if (!let_go)
            let_go = key_down() < 0;
        else if ((key = finger()) >= 0)
            break;
        const uint32_t asleep = hal_millis() - since;
        hal_sleep_deep(asleep < SLEEP_SOON_MS    ? SLEEP_LOOK_MS
                       : asleep < SLEEP_LATER_MS ? SLEEP_LATER_LOOK_MS
                                                 : SLEEP_LAST_LOOK_MS);
    }
    hal_pin_wakes(BOARD_GO, false);
    hal_pin_write(BOARD_HOLD, true);
    if (gyro_works)
        gyro_works = gyro_start();
    beat_due = hal_millis();
    last_us = hal_micros();
    /* An arrow counts at once and, however long the finger stays, once. GO and CLEAR only wake the car up. */
    keys_start();
    forget_keys();
    if (key >= 0 && key < ARROWS)
        arrow_news[key] = true;
    if (key < 0) {
        say("unplugged, steps: ");
        say_number(steps);
        say("\n");
        PLAY(tune_ready);
    }
}

int main(void) {
    hal_pin_mode(BOARD_HOLD, HAL_OUT);
    hal_pin_write(BOARD_HOLD, true);
    hal_pin_mode(BOARD_MOTORS, HAL_OUT);
    motors_off();
    hal_watchdog_start(300);

    hal_pin_mode(BOARD_EYELIGHT, HAL_OUT);
    hal_pin_mode(BOARD_L_UP, HAL_OUT);
    hal_pin_mode(BOARD_L_DOWN, HAL_OUT);
    hal_pin_mode(BOARD_L_LEFT, HAL_OUT);
    hal_pin_mode(BOARD_L_RIGHT, HAL_OUT);
    hal_pin_mode(BOARD_L_BAD, HAL_OUT);
    hal_pin_mode(BOARD_CHARGER, HAL_IN);
    hal_pin_mode(BOARD_FORKLIGHT, HAL_OUT);
    keys_start();
    buzzer_init(&sound, BOARD_TONE);
    hal_uart_init(BOARD_SAY, 115200);

    gyro_works = gyro_start();
    recall();
    supply_mv = (uint16_t)hal_supply_mv();
    cell_half = hal_adc_read(BOARD_CELL);
    cell_mv = cell_now();
    beat_due = hal_millis();
    last_us = hal_micros();

    /* The press that switched it on is no order to walk. */
    while (hal_pin_read(BOARD_GO))
        beat();
    for (int i = 0; i < 10; i++)
        beat();
    quiet = !hal_pin_read(BOARD_K_CLEAR);
    go_news = clear_news = false;
    say(gyro_works ? "ready\n" : "gyro does not answer\n");
    if (gyro_works)
        PLAY(tune_ready);
    else {
        PLAY(tune_bad);
        hal_pin_write(BOARD_L_BAD, true);
    }

    uint32_t last_key = hal_millis(), shown = 0;
    int showing = -1;
    for (;;) {
        beat();
        const uint32_t now = hal_millis();
        for (int i = 0; i < ARROWS; i++) {
            if (!arrow_news[i])
                continue;
            arrow_news[i] = false;
            last_key = now;
            puzzled = false;
            hal_pin_write(BOARD_L_BAD, false);
            if (steps == MOST_STEPS) {
                say("full\n");
                PLAY(tune_full);
                continue;
            }
            program[steps++] = (uint8_t)i;
            const char word[] = {'+', letters[i], ' ', 0};
            say(word);
            say_number(steps);
            say("\n");
            PLAY(tune_key[i]);
            for (int k = 0; k < ARROWS; k++)
                light(k, k == i);
            showing = i;
            shown = now;
        }
        if (showing >= 0 && now - shown > 200) {
            light(showing, false);
            showing = -1;
        }
        if (clear_news) {
            clear_news = false;
            last_key = now;
            steps = 0;
            puzzled = false;
            hal_pin_write(BOARD_L_BAD, false);
            say("cleared\n");
            PLAY(tune_clear);
        }
        if (puzzled)
            hal_pin_write(BOARD_L_BAD, now % 500 < 250);
        if (button_held(&key_clear) > 2000) {
            switch_off();
            last_key = hal_millis();
            continue;
        }
        if (button_held(&keys[UP]) > 2000 && button_held(&keys[DOWN]) > 2000 && gyro_works) {
            test_wheels();
            steps = 0;
            forget_keys();
            last_key = hal_millis();
        }
        if (button_held(&keys[LEFT]) > 2000 && button_held(&keys[RIGHT]) > 2000 && gyro_works) {
            calibrate();
            steps = 0; /* the two arrows that began it */
            for (int i = 0; i < ARROWS; i++)
                arrow_news[i] = false;
            last_key = hal_millis();
        }
        if (go_news) {
            go_news = false;
            if (steps)
                run();
            else {
                say("no steps\n");
                PLAY(tune_full);
            }
            for (int i = 0; i < ARROWS; i++)
                arrow_news[i] = false;
            last_key = hal_millis();
        }
        const uint32_t patience = charger() ? SLEEP_CHARGING_MS : SLEEP_MS, idle = hal_millis() - last_key;
        if (idle > patience) {
            switch_off();
            last_key = hal_millis();
        } else if (idle > DOZE_MS && !puzzled && key_down() < 0)
            doze(last_key + patience + 1);
    }
}
