/* A thousand cars for the time in which `nihilo sim` plays one. car/fw/main.c and the models of the packages (desk,
 * motor, disc, fork) run as they stand; between them here are only two windings, the shafts, the gyro and the hands of
 * a child. What it leaves out: the circuit, and the time that the chip takes to reckon. What is found here `nihilo sim`
 * has to confirm.
 *
 *     many KIND STEPS FROM TO
 *
 * walks STEPS, such as FLFLFLFL, with the cars FROM to TO-1 and writes a line for each: what it said last, how far it
 * stands from where it should, the number of the car. The same number is always the same car. KIND: `slippery` and
 * `small` are usual cars on a smooth, dusty table, `small` with tyres of 64 mm; `twenty` is that of the scenario of
 * this name; `any` has every part, table and tyre anywhere within its range. TELL in the environment shows all that was
 * said. */
#define _DEFAULT_SOURCE
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#include "desk.h"
#include "hal.h"
#include "hal_mcu.h"
#include "hal_sleep.h"
#include "hal_spi.h"
#include "hal_store.h"
#include "nh_model.h"

#define DT 5e-5 /* s */
#define DEGREES 57.29577951308232
#define SWITCHES 0.28 /* ohm of a bridge, both switches */
#define HENRIES 1e-3
#define CELL 3.97      /* V at rest */
#define CELL_OHMS 0.17 /* with its wires */

int car_main(void);
extern const nh_model desk_model, tt_motor_model, disc_model, itr9608_model;

/* ------------------------------------------------------------------ what the models call */

typedef struct {
    nh_part *by[4]; /* who has said something about this shaft */
    double torque[4], inertia[4], dry[4], viscous[4], angle, speed;
    int n;
} shaft;
struct nh_part {
    const nh_model *model;
    void *state;
    double stimulus[16], param[8];
    shaft *pin[8];
    nh_time wake;
    double kt, amps, light; /* of a motor; what the transistor of a fork lets through, A */
};
enum { DESK, MOTOR, DISC = MOTOR + 2, FORK = DISC + 2, PARTS = FORK + 4 };
static nh_part parts[PARTS];
static shaft wheels[2], body, eyes[4], slots[4];
static nh_time now;
static char ruler[20000], said[20000];
static size_t ruler_n, said_n;
static bool fault, pins[PINS];

static int slot_of(shaft *s, nh_part *p) {
    for (int i = 0; i < s->n; i++)
        if (s->by[i] == p)
            return i;
    s->by[s->n] = p;
    return s->n++;
}
nh_time nh_now(const nh_part *p) {
    (void)p;
    return now;
}
void nh_wake_at(nh_part *p, nh_time at) {
    p->wake = at;
}
double nh_stimulus(nh_part *p, int index) {
    return p->stimulus[index];
}
double nh_param(nh_part *p, int index) {
    return p->param[index];
}
double nh_angle(nh_part *p, int pin) {
    return p->pin[pin]->angle;
}
double nh_speed(nh_part *p, int pin) {
    return p->pin[pin]->speed;
}
void nh_torque(nh_part *p, int pin, double value) {
    shaft *s = p->pin[pin];
    s->torque[slot_of(s, p)] = value;
}
void nh_inertia(nh_part *p, int pin, double value) {
    shaft *s = p->pin[pin];
    s->inertia[slot_of(s, p)] = value;
}
void nh_friction(nh_part *p, int pin, double dry, double viscous) {
    shaft *s = p->pin[pin];
    const int i = slot_of(s, p);
    s->dry[i] = dry;
    s->viscous[i] = viscous;
}
nh_shaft_load nh_on_shaft(nh_part *p, int pin) {
    const shaft *s = p->pin[pin];
    nh_shaft_load all = {0, 0};
    for (int i = 0; i < s->n; i++)
        if (s->by[i] != p)
            all.torque += s->torque[i], all.inertia += s->inertia[i];
    return all;
}
/* 220 ohm between 3.3 V and a diode of 1.2 V: 9 mA. */
double nh_amps(nh_part *p, int element) {
    (void)element;
    return p->model == &itr9608_model ? (pins[BOARD_FORKLIGHT] ? 9e-3 : 0) : p->amps;
}
void nh_tune(nh_part *p, int what, double value) {
    (void)what;
    *(p->model == &itr9608_model ? &p->light : &p->kt) = value;
}
void nh_console(nh_part *p, uint8_t byte) {
    (void)p;
    if (ruler_n < sizeof ruler - 1)
        ruler[ruler_n++] = (char)byte;
}
void nh_fault(nh_part *p, const char *format, ...) {
    (void)p, (void)format;
    fault = true;
}

/* ------------------------------------------------------------------ a millisecond */

static uint32_t dice, ms, past_ms; /* us by which the program is late in this millisecond: past_ms */
static double duty[2], bridge[4], cell = CELL, late[3], ohms[2];
static double gain[4] = {1, 1, 1, 1}, bias, scale; /* of the eyes; of the gyro, degrees/s and a share */

static double chance(void) {
    dice ^= dice << 13, dice ^= dice >> 17, dice ^= dice << 5;
    return dice / 4294967296.0;
}
static double within(double least, double most) {
    return least + (most - least) * chance();
}

static void turn(shaft *s, double torque) {
    double inertia = 0, dry = 0;
    for (int i = 0; i < s->n; i++)
        torque += s->torque[i] - s->viscous[i] * s->speed, inertia += s->inertia[i], dry += s->dry[i];
    if (s->speed == 0 && fabs(torque) <= dry)
        return;
    const double against = s->speed ? s->speed : torque, free = s->speed + torque / inertia * DT,
                 less = dry / inertia * DT;
    s->speed = fabs(free) > less ? free - copysign(less, s->speed ? free : against) : 0;
    s->angle += s->speed * DT;
}

static void hands(void);

static void pass(uint32_t time) {
    for (; time; time--) {
        double drawn = 0.045;
        late[2] = late[1], late[1] = late[0], late[0] = body.n ? body.torque[0] : 0;
        for (int step = 0; step < 20; step++) {
            now += 50 * NH_US;
            for (int i = 0; i < 2; i++) {
                nh_part *m = &parts[MOTOR + i];
                const double all = ohms[i] + SWITCHES;
                m->amps = pins[BOARD_MOTORS] ? (m->amps * HENRIES + (duty[i] * cell - m->kt * wheels[i].speed) * DT) /
                                                   (HENRIES + all * DT)
                                             : 0;
                turn(&wheels[i], m->kt * m->amps);
                if (step == 0)
                    drawn += fabs(duty[i] * m->amps);
            }
            for (int i = 0; i < PARTS; i++)
                if (parts[i].wake <= now) {
                    parts[i].wake = NH_NEVER;
                    parts[i].model->wake(&parts[i], parts[i].state);
                }
        }
        cell += (CELL - CELL_OHMS * drawn - cell) * 0.4;
        ms++;
        past_ms = (uint32_t)(200 * chance());
        hands();
    }
}

/* ------------------------------------------------------------------ the hal */

static bool finger[PINS];
static uint32_t let_go[PINS];
static const int arrows[] = {BOARD_K_UP, BOARD_K_DOWN, BOARD_K_LEFT, BOARD_K_RIGHT};

/* A contact bounces for 3 ms when it opens. */
static bool down(int key) {
    return finger[key] || (let_go[key] && ms - let_go[key] < 3 && chance() < 0.5);
}
bool hal_pin_read(hal_pin pin) {
    if (pin == BOARD_GO)
        return down(pin);
    if (pin >= BOARD_K_UP && pin <= BOARD_K_CLEAR)
        return !down(pin); /* these pull their pins down */
    return pins[pin];
}
void hal_pin_mode(hal_pin pin, hal_mode mode) {
    (void)pin, (void)mode;
}
void hal_pin_write(hal_pin pin, bool high) {
    pins[pin] = high;
}
uint32_t hal_millis(void) {
    return ms;
}
uint32_t hal_micros(void) {
    return ms * 1000 + past_ms;
}
void hal_idle(void) {
    pass(1);
}
void hal_sleep_ms(uint32_t time) {
    pass(time);
}
uint32_t hal_sleep_deep(uint32_t time) {
    pass(time + 5);
    return time;
}
int hal_pin_wakes(hal_pin pin, bool on) {
    (void)pin, (void)on;
    return HAL_OK;
}
uint32_t hal_supply_mv(void) {
    return 3300;
}
void hal_watchdog_start(uint32_t time) {
    (void)time;
}
void hal_watchdog_feed(void) {}
void hal_uart_init(hal_uart port, uint32_t baud) {
    (void)port, (void)baud;
}
void hal_uart_puts(hal_uart port, const char *text) {
    (void)port;
    for (; *text && said_n < sizeof said - 1; text++)
        said[said_n++] = *text;
}
void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t permille) {
    if (out == BOARD_TONE)
        return;
    bridge[out] = hertz ? permille / 1000.0 : 0;
    for (int i = 0; i < 2; i++)
        duty[i] = bridge[2 * i] - bridge[2 * i + 1]; /* both high: the motor is shorted, the same as no voltage */
}
uint16_t hal_adc_read(hal_adc in) {
    double volts = cell / 2;
    if (in <= BOARD_RIGHT_B)
        volts = parts[FORK + in].light * 1000; /* 1 kohm */
    else if (in < BOARD_CELL) {
        const int eye = in - BOARD_EYE_FL; /* 0.9 mA at 9 mm and 9 mA over a white card, in 3.3 kohm */
        volts = pins[BOARD_EYELIGHT] && eyes[eye].n ? 0.54 * 0.9 * 3.3 * gain[eye] * (eyes[eye].inertia[0] - 1) : 0;
    }
    volts = fmin(volts, 3) + 1e-3 * (chance() - 0.5);
    return (uint16_t)fmax(0, volts / 3.3 * 65535);
}
int hal_spi_init(hal_spi bus, uint32_t hertz, int mode) {
    (void)bus, (void)hertz, (void)mode;
    return HAL_OK;
}
static void put(uint8_t *to, double value) {
    const int16_t n = (int16_t)lround(fmin(32767, fmax(-32768, value)));
    to[0] = (uint8_t)n, to[1] = (uint8_t)((uint16_t)n >> 8);
}
/* The gyro: who it is, and turn and gravity as it feels them, 2 ms late and with a noise of 0.07 degrees/s. */
void hal_spi_exchange(hal_spi bus, hal_pin select, const uint8_t *out, uint8_t *in, size_t n) {
    (void)bus, (void)select;
    if (!in)
        return;
    memset(in, 0, n);
    if ((out[0] & 0x7f) == 0x0f)
        in[1] = 0x6a;
    if ((out[0] & 0x7f) == 0x26) {
        const double up = body.n ? body.inertia[0] - 2 : 1;
        double noise = -6;
        for (int i = 0; i < 12; i++)
            noise += chance();
        put(in + 1, ((late[2] * DEGREES + bias) * (1 + scale) + 0.07 * noise) / 17.5e-3);
        put(in + 3, sqrt(fmax(0, 1 - up * up)) / 0.061e-3);
        put(in + 7, up / 0.061e-3);
    }
}
int hal_store_read(void *to, size_t n) {
    (void)to, (void)n;
    return HAL_EDATA; /* a new car: nothing is kept there */
}
int hal_store_write(const void *from, size_t n) {
    (void)from, (void)n;
    return HAL_OK;
}

/* ------------------------------------------------------------------ a child, and what came of it */

static const char *steps;

static void tell(void) {
    double x = 0, y = 0, yaw = 0, at[3] = {0, 0, 0};
    for (const char *c = steps; *c; c++) {
        const double way = *c == 'F' || *c == 'L' ? 1 : -1;
        if (*c == 'L' || *c == 'R')
            yaw += way * 90;
        else
            x += way * 100 * cos(yaw / DEGREES), y += way * 100 * sin(yaw / DEGREES);
    }
    for (const char *c = ruler; (c = strstr(c, "stop ")); c++)
        sscanf(c, "stop %*d at %lf mm, %lf mm, %lf deg", &at[0], &at[1], &at[2]);
    const char *end = strstr(said, "stop ");
    end = end ? end : strstr(said, "done ");
    end = end ? end : "nothing";
    printf("%.*s%s%s | %.1f mm %.2f deg off | ", (int)strcspn(end, "\n"), end, strstr(ruler, "MISSED") ? " MISSED" : "",
           fault ? " FAULT" : "", hypot(at[0] - x, at[1] - y), at[2] - yaw);
    if (getenv("TELL"))
        printf("\n%s%s", said, ruler);
    fflush(stdout);
    _exit(0);
}

/* GO switches it on, a key for each step, GO again; a quarter of a second after its last word the ruler has it. */
static void hands(void) {
    static uint32_t over;
    const uint32_t count = (uint32_t)strlen(steps);
    finger[BOARD_GO] = ms < 100;
    for (uint32_t i = 0; i <= count; i++) {
        const int key = i == count ? BOARD_GO : arrows[strchr("FBLR", steps[i]) - "FBLR"];
        const uint32_t at = 300 + 130 * i;
        finger[key] |= ms >= at && ms < at + 60;
        if (ms == at + 60)
            finger[key] = false, let_go[key] = ms;
    }
    if (!over && (strstr(said, "stop ") || strstr(said, "done ")))
        over = ms + 250;
    if ((over && ms > over) || ms > 5000 + 2500 * count)
        tell();
}

static void build(const char *kind, uint32_t number) {
    dice = number * 2654435761u + 1;
    for (int i = 0; i < 8; i++)
        chance();
    const bool any = !strcmp(kind, "any");
    const double desk[] = {0.6, 0.6, 0.065, 1, 0.005, 1, 1, 0, 0, 2.9, 0, 1, 0},
                 car[] = {0.130, 0.0545, 0.043, 0.035, 0.27};
    parts[DESK].model = &desk_model;
    memcpy(parts[DESK].stimulus, desk, sizeof desk);
    memcpy(parts[DESK].param, car, sizeof car);
    shaft *const pins_of[] = {&wheels[0], &wheels[1], &body, &eyes[0], &eyes[1], &eyes[2], &eyes[3]};
    memcpy(parts[DESK].pin, pins_of, sizeof pins_of);
    for (int i = 0; i < 2; i++) {
        nh_part *m = &parts[MOTOR + i], *d = &parts[DISC + i];
        const double usual[] = {3.5, 0.2065, 1, 1.5, 0};
        const double other[] = {within(2.7, 4.4), within(0.186, 0.227), within(0.6, 1.6), within(1, 2), 0};
        m->model = &tt_motor_model, d->model = &disc_model;
        memcpy(m->stimulus, any ? other : usual, sizeof usual);
        d->stimulus[0] = any ? within(0.4, 0.6) : 0.5;
        d->stimulus[1] = any ? within(-0.6e-3, 0.6e-3) : 0;
        d->stimulus[2] = chance();
        d->param[0] = 7.35e-3, d->param[1] = 7.9e-3;
        m->pin[2] = d->pin[0] = &wheels[i];
        d->pin[1] = &slots[2 * i], d->pin[2] = &slots[2 * i + 1];
    }
    for (int i = 0; i < 4; i++) {
        parts[FORK + i].model = &itr9608_model;
        parts[FORK + i].stimulus[0] = any ? within(1, 8) : 2;
        parts[FORK + i].pin[4] = &slots[i];
        gain[i] = any ? within(0.5, 2.1) : 1;
    }
    double *table = parts[DESK].stimulus;
    if (!strcmp(kind, "slippery") || !strcmp(kind, "small"))
        table[STIM_GRIP] = 0.25, table[STIM_TURNS] = 0.7;
    if (!strcmp(kind, "small"))
        table[STIM_WHEEL] = 0.064;
    if (!strcmp(kind, "twenty")) {
        table[STIM_GRIP] = 0.25, table[STIM_TURNS] = 0.8, scale = 0.01, bias = 3;
        parts[MOTOR].stimulus[1] = 0.19, parts[MOTOR + 1].stimulus[1] = 0.225;
    }
    if (any) {
        table[STIM_GRIP] = within(0.25, 1), table[STIM_BRIGHT] = within(0.2, 1),
        table[STIM_WHEEL] = within(0.064, 0.066);
        table[STIM_TURNS] = within(0.7, 1.2), table[STIM_CREEP] = within(0, 0.01), table[STIM_BACK] = within(0.5, 5);
        bias = within(-3, 3), scale = within(-0.01, 0.01);
    }
    for (int i = 0; i < PARTS; i++) {
        nh_part *p = &parts[i];
        p->state = calloc(1, p->model->state_size);
        p->wake = NH_NEVER;
        if (i == MOTOR || i == MOTOR + 1)
            ohms[i - MOTOR] = p->stimulus[0], p->kt = p->stimulus[1];
        p->model->power(p, p->state, true);
        if (p->wake != NH_NEVER)
            p->wake += (nh_time)(chance() * 1000) * NH_US;
    }
}

int main(int argc, char **argv) {
    if (argc != 5 || strspn(argv[2], "FBLR") != strlen(argv[2])) {
        fprintf(stderr, "many KIND STEPS FROM TO, KIND: slippery, small, twenty, any, usual; STEPS of F, B, L, R\n");
        return 2;
    }
    steps = argv[2];
    for (uint32_t number = (uint32_t)atoi(argv[3]); number < (uint32_t)atoi(argv[4]); number++) {
        fflush(stdout);
        const pid_t car = fork(); /* the program never ends, and begins each time with an empty memory */
        if (car == 0) {
            build(argv[1], number);
            car_main();
            _exit(1);
        }
        int how = 0;
        if (car < 0 || waitpid(car, &how, 0) != car || how != 0) {
            fprintf(stderr, "car %u has crashed\n", number);
            return 1;
        }
        printf("%u\n", number);
    }
    return 0;
}
