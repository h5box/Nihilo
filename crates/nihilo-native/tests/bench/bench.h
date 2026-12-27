/* bench.h - one model on its own in ideal surroundings, for tests of packages.
 *
 * Wires switch at once and supplies are perfect; the real thing is rt/. Before
 * every callback the state moves to another address, so a model that keeps a
 * pointer into it fails here. Compile the model with its names in front (see
 * nihilo_native::names).
 */
#ifndef BENCH_H
#define BENCH_H

#include "nh_model.h"

typedef struct bench bench;

/* A part at time 0, off. Set parameters and knobs before switching it on. */
bench *bench_new(const nh_model *m, int pins);
void bench_free(bench *b);
/* The state of the part moves before each call, so that a pointer kept for longer shows. For a big state and a long
 * test, which is not about that: only before one call in so many. */
void bench_moves_every(bench *b, int calls);

void bench_param(bench *b, int index, double value);
void bench_ambient(bench *b, double celsius);
void bench_stimulus(bench *b, int index, double value);
void bench_power(bench *b, bool on);
/* What nh_which() says; 0 at the start. */
void bench_which(bench *b, uint64_t which);

/* What the outside does to a pin: nothing, or hold it. It wins against the
 * model's output, and that against pulls; an undriven pin is low. */
void bench_wire(bench *b, int pin, nh_out level);
/* A resistor to the supply outside, as on a bus. */
void bench_pull_up(bench *b, int pin);
void bench_volts(bench *b, int pin, double volts);
/* What nh_hangs() says of a pin that the part neither drives nor pulls. No pin hangs until a test says so. */
void bench_hangs(bench *b, int pin, bool hangs);
/* What nh_amps() tells of an element; 0 at the start. */
void bench_amps(bench *b, int element, double amps);
/* Somebody's nh_pwm() at this input. The model has to be on; hertz 0 ends it. */
void bench_pwm(bench *b, int pin, double hertz, double duty);
void bench_console(bench *b, uint8_t byte);

/* Goes on until `t`, waking the model when it asked for it. */
void bench_run(bench *b, nh_time t);
nh_time bench_now(const bench *b);

/* What the model does. */
nh_out bench_drives(const bench *b, int pin);
nh_out bench_pulls(const bench *b, int pin);
double bench_hertz(const bench *b, int pin, double *duty); /* of nh_pwm(), or 0; `duty` may be NULL */
bool bench_level(const bench *b, int pin);
double bench_load(const bench *b, int pin);
/* Pulse trains: whether nh_pulses_heard() says so of a pin, and the last one, which began at `at`; 0 Hz
 * once an nh_drive() has ended it. `times`: calls so far. */
typedef struct bench_train {
    nh_time at;
    double hertz, duty;
    bool around;
    int times;
} bench_train;
void bench_hears_pulses(bench *b, int pin, bool on);
bench_train bench_pulses(const bench *b, int pin);
double bench_tuned(const bench *b, int element_param); /* NAN: untouched */
double bench_leans(const bench *b, int element_param); /* by so much from what it has from outside */
nh_frame bench_frame(bench *b);                        /* pixels stay valid until the next call */
void *bench_state(bench *b);                           /* until the next callback */

/* Level changes of all pins so far. */
typedef struct bench_edge {
    nh_time at;
    int pin;
    bool high;
} bench_edge;
int bench_edges(const bench *b, const bench_edge **list);

/* I2C as the runtime delivers it: bytes to one port. Returns the number of
 * bytes acknowledged, -1 if the address was not. */
int bench_i2c_write(bench *b, int port, const uint8_t *bytes, int n, bool stop);
int bench_i2c_read(bench *b, int port, uint8_t *bytes, int n);
/* One byte to address 0. */
bool bench_i2c_general(bench *b, int port, uint8_t byte);

/* Transfers. What a port that nh_attach() has given pins sends goes over them bit by bit, and what the
 * test puts on the wires is told to the model as a message, both for NH_UART and NH_HALF with a
 * receiver after nh_listen(), and for a controller on NH_SPI. A message at any other port, such as
 * CAN, waits until the test says that it is over. */
const nh_msg *bench_sending(const bench *b, int port); /* or NULL */
void bench_over(bench *b, int port, bool good);
/* The same for one that was damaged */
void bench_spoil(bench *b, int port);
/* Whether a port that takes messages is at the other end; none is at first. */
void bench_hearing(bench *b, int port, bool someone);
/* A message reaches the port. */
void bench_tell(bench *b, int port, const nh_msg *m);
/* One word of a controller of SPI, as the runtime hands it to a target; returns what goes out during the next.
 * `cs` is a pin of the part like the others, and has to be low. */
uint32_t bench_spi(bench *b, int port, uint32_t in, int bits);
/* The same with the time that it takes: `bit` for each. What the controller reads meanwhile comes back, which is what
 * the call before has returned, or what nh_answer_from() says. */
uint32_t bench_word(bench *b, int port, uint32_t in, int bits, nh_time bit);
/* A frame of a controller of I2S is over, `bits` clocks for each channel; returns in which channels the part puts `out`
 * on the wire during the next one. The time is that of the test, which has to let it pass. */
unsigned bench_sound(bench *b, int port, uint32_t left, uint32_t right, int bits, double frames, uint32_t out[2]);
/* What the model has said with nh_listen(), or NULL */
const nh_msg *bench_listens(const bench *b, int port);

/* The last packet that went out with nh_radio(), and one that comes in. */
const void *bench_aired(const bench *b, size_t *length);
void bench_radio(bench *b, const void *bytes, size_t length);

const char *bench_said(const bench *b); /* bytes given to nh_console() */
const char *bench_log(const bench *b);  /* notes and faults, one per line */
int bench_faults(const bench *b);

/* Ends the test program with a message when `ok` is false. */
#define CHECK(ok) bench_check((ok), #ok, __FILE__, __LINE__)
#define CHECK_NEAR(value, want, error) bench_near((value), (want), (error), #value, __FILE__, __LINE__)
void bench_check(bool ok, const char *text, const char *file, int line);
void bench_near(double value, double want, double error, const char *text, const char *file, int line);

#endif
