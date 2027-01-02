/* nh_model.h - what a behavioural model of a part is written against.
 *
 * A model is one C11 file inside a package. It defines one `const nh_model`,
 * named in the package by `behavior "file.c" { symbol .. }`, and talks to the
 * rest of the device only through the callbacks and services declared here.
 *
 * Rules every model keeps:
 *
 *  - All state lives in the block passed to each callback. No globals, no heap,
 *    no pointers inside the state (not even into itself): the runtime takes
 *    snapshots by copying bytes and may continue a copy elsewhere.
 *  - The same inputs give the same outputs. No clocks, no I/O, no rand().
 *  - A device misused by its circuit or firmware says so with nh_fault().
 *
 * What a model can rely on:
 *
 *  - Callbacks come in the order of their times. nh_now() is the exact moment
 *    at which the event was due and does not move during a callback.
 *  - Services only take notes. No callback ever runs inside another one, so an
 *    output changed here reaches other parts after this callback has returned.
 *  - While a part is off its inputs read low. Loss of supply cancels the wake-up
 *    asked for, releases outputs and pulls, ends the loads, returns tuned
 *    parameters to their initial values and forgets a transfer under way.
 *
 * The compiler puts names of the part in front of the model: PIN_<name>,
 * PORT_<name>, STIM_<name>, PARAM_<name>, ELEM_<element>_<param> and, for a circuit
 * element as a whole, ELEMENT_<element>, all upper case with every character that C does
 * not allow in names turned into `_`.
 */
#ifndef NH_MODEL_H
#define NH_MODEL_H

#define NIHILO_API 1 /* what a source, a package and C are written against: `nihilo = 1` in nihilo.toml */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Picoseconds since the start of the simulation. */
typedef uint64_t nh_time;
#define NH_NEVER UINT64_MAX
#define NH_NS ((nh_time)1000)
#define NH_US (1000 * NH_NS)
#define NH_MS (1000 * NH_US)
#define NH_S (1000 * NH_MS)

/* One placed part of one simulated device. Opaque. */
typedef struct nh_part nh_part;

typedef enum { NH_Z, NH_LOW, NH_HIGH } nh_out;

typedef struct nh_frame {
    uint16_t width, height;
    bool rgb;        /* 3 bytes per pixel instead of 1 grey byte */
    uint8_t *pixels; /* rows top to bottom; room for NH_FRAME_BYTES */
} nh_frame;
#define NH_FRAME_BYTES (320 * 240 * 3)

/* The letters of a driver for a display: 0x20 to 0x7f, each 8 pixels wide and high, one byte for each column from
 * left to right, bit 0 at the top. The last column is empty but for the lowest row, and 0x7f is a degree sign. */
typedef struct nh_font {
    const uint8_t (*glyphs)[8];
    /* Where larger letters have slopes and not stairs: a corner of a pixel that has become many takes the other
     * colour if both neighbours that it touches have it and the two across have not. */
    bool smooth;
} nh_font;

/* A transfer: one character of a serial line, one word over SPI, one frame of CAN or of I2S, one packet of USB. It is
 * one event with the time that it takes on the wire, not its edges. The wires count all the same, see "transfers"
 * below. */
typedef struct nh_msg {
    uint32_t id;      /* CAN identifier; USB: see NH_USB_OUT */
    uint32_t bit_ps;  /* length of a bit; of CAN FD in the slow phase; see NH_BAD */
    uint32_t fast_ps; /* in the fast one, or 0 */
    uint8_t flags;
    uint8_t bits;     /* of a serial character, 5 to 9, of an SPI word, 1 to 32, or of each half of a frame of I2S */
    uint8_t length;   /* bytes in data; for characters and words the runtime fills it in */
    uint8_t data[64]; /* of a character or a word the lowest byte first */
} nh_msg;

/* `flags`. What came over the wire is not what was sent, or nothing that makes sense. bit_ps of a serial
 * character is then that of who sent it, for a word to the user: a real receiver does not know it. Where
 * somebody made it bit by bit, and in a line that is held low, it is the receiver's own. */
#define NH_BAD 0x01
/* Serial characters. BREAK: the line is low for a whole character or longer. Without EVEN and
 * ODD there is no parity bit, without STOP2 one stop bit. */
#define NH_BREAK 0x02
#define NH_EVEN 0x04
#define NH_ODD 0x08
#define NH_STOP2 0x10
/* Serial, for nh_listen() only. A line that is low when the receiver comes on is a start bit that begins now.
 * Without it one waits until the line falls. */
#define NH_FROM_LOW 0x20
/* CAN. EXTENDED: 29 bits of identifier; FD: up to 64 bytes, in the fast phase with fast_ps. */
#define NH_EXTENDED 0x02
#define NH_FD 0x04
#define NH_REMOTE 0x08
/* CAN, for nh_listen() only. SILENT: neither acknowledges nor disturbs. PASSIVE: too many errors,
 * it acknowledges but does not disturb. */
#define NH_SILENT 0x10
#define NH_PASSIVE 0x20
/* SPI. LSB: the lowest bit goes first. */
#define NH_CPHA 0x02
#define NH_CPOL 0x04
#define NH_LSB 0x08

/* I2S. The first half of a frame, with `ws` low, is the left channel. `data` has two numbers of 32 bits, see
 * nh_sample(): in the uppermost `bits` of each what goes over the wire, the highest bit first. That it comes one
 * clock later than the change of `ws`, as Philips wants it, needs nobody's care here. */
#define NH_LEFT 1u
#define NH_RIGHT 2u

/* USB. `id` is the identifier of a packet as it goes over the wire, one of these, and from bit 8 on the
 * 11 bits of a token: address and endpoint << 7, or the number of the frame. Data has 0 to 64 bytes.
 * Checksums and stuffing are the runtime's, and so is the pause before a packet. */
enum {
    NH_USB_OUT = 0xe1,
    NH_USB_IN = 0x69,
    NH_USB_SOF = 0xa5,
    NH_USB_SETUP = 0x2d,
    NH_USB_DATA0 = 0xc3,
    NH_USB_DATA1 = 0x4b,
    NH_USB_ACK = 0xd2,
    NH_USB_NAK = 0x5a,
    NH_USB_STALL = 0x1e,
};
#define NH_USB_BIT_PS 83333u /* 12 Mbit/s */

/* A pulse train. Its periods begin at `start` and every 1 / hertz s after it; the output is high for the share
 * `duty` of each, in the middle, or at both ends if it is `around`. */
typedef struct nh_pulses {
    nh_time start;
    double hertz, duty;
    bool around;
} nh_pulses;

typedef struct nh_model {
    const char *name;
    /* Bytes of state. Zeroed before every power-up, but for the first `keeps` of them: those are zero
     * when the simulation begins and stay as they are while the part is off, as a flash does. Not for a controller. */
    size_t state_size, keeps;

    /* The supply rose above the `on` voltage, or fell below `off`. While off, a
     * model gets no other callback, drives nothing and draws nothing. A part
     * without a supply is switched on once, at time 0. When a part comes on its
     * inputs have taken the levels of their nets, and levels, voltages, knobs and
     * parameters can be asked for. */
    void (*power)(nh_part *p, void *state, bool on);

    /* The time given to nh_wake_at() has come. */
    void (*wake)(nh_part *p, void *state);

    /* An input changed its mind. Thresholds come from the pin definition. Each
     * pin that is high at power-up is reported right after power(); one that is
     * low is not, so ask nh_level(). */
    void (*edge)(nh_part *p, void *state, int pin, bool high);

    /* Someone turned a knob: a scenario, an attack, a person at the viewer.
     * While it is being turned slowly this comes at the start, at least every
     * millisecond, and at the end. A part without a supply that is turned at 0 s
     * hears of it right after power(); one that is off does not, so ask
     * nh_stimulus() in power(). */
    void (*stimulus)(nh_part *p, void *state, int index, double value);

    /* I2C target. The runtime decodes the wires bit by bit for every `port ..
     * I2C` of the part, matches the address and drives SDA; the model deals in
     * bytes. The return value of start and write is the acknowledge.
     *
     * The runtime samples SDA when SCL rises and changes SDA 100 ns after SCL has
     * fallen, both at this part's own pins. If SCL falls again before that, the
     * later change takes the place of the earlier; START and STOP cancel it. A
     * repeated START ends the transfer before it without a stop. i2c_stop comes
     * once per STOP, only to the target that was addressed. When SCL is faster than `max` of the port allows by more
     * than 5 %, in two periods running after a START, the part that is addressed gets a fault in its name, whether it
     * answers or not. */
    bool (*i2c_start)(nh_part *p, void *state, int port, bool read);
    bool (*i2c_write)(nh_part *p, void *state, int port, uint8_t byte);
    uint8_t (*i2c_read)(nh_part *p, void *state, int port);
    void (*i2c_stop)(nh_part *p, void *state, int port);
    /* A byte to address 0, the general call to every target on the bus; true to
     * acknowledge it. The address itself is acknowledged for each part whose model
     * has this, and for no other. Neither i2c_start nor i2c_stop comes with it. */
    bool (*i2c_general)(nh_part *p, void *state, int port, uint8_t byte);
    /* Whether it now answers at this address too, beside the one of its port: `also` in the package.
     * If so, i2c_start and the others follow as they do at its own. */
    bool (*i2c_also)(nh_part *p, void *state, int port, uint8_t address);

    /* A transfer has reached this port, at the moment its last bit has come. On `spi` that is
     * for the controller what the target has answered meanwhile. A serial port of a model with edge()
     * that has never called nh_listen() puts characters together itself when somebody makes them bit
     * by bit: it gets those by edge() and whole ones by heard(), and none by both. */
    void (*heard)(nh_part *p, void *state, int port, const nh_msg *m);
    /* What this port has sent is over, and the next may follow. `good` is false on CAN if nobody
     * acknowledged it, or if it was damaged, and then it has NH_BAD; sending it again is up to
     * the model. Elsewhere nobody can know, and `good` is always true. Before heard() of the
     * others. */
    void (*sent)(nh_part *p, void *state, int port, const nh_msg *m, bool good);
    /* SPI target. `bits` is 0 when its `cs` has just gone low, and otherwise the length of its
     * words: `in` is one that has come. What it returns is shifted out during the next one, from
     * the highest of its `bits` on, unless it is told NH_LSB. That cs has gone high comes as an
     * edge(). A word is as long as nh_listen() says, 8 bits if it says nothing, however long
     * those of the controller are. */
    uint32_t (*spi)(nh_part *p, void *state, int port, uint32_t in, int bits);
    /* I2S target. A frame is over: `in` has what was on `play`, all ones or zeros if nobody puts anything there. The
     * part puts what `out` says for the left and the right channel on `record` during the next frame, in the channels
     * that it returns, NH_LEFT | NH_RIGHT, and lets go of the wire in the other. Nothing comes while there is no clock
     * at `bck` or `ws`. */
    unsigned (*sound)(nh_part *p, void *state, int port, const nh_msg *in, uint32_t out[2]);
    /* An input is given a pulse train by nh_pwm(), at the start of the first period that is as `pulses`
     * says. All that change at one moment are told one after the other before any wake() of that
     * moment. hertz 0: it has ended. False: this part wants to see the edges, now and until it calls
     * nh_pulses_again(). They are on the wire anyway where every pulse counts, in `exact`, and if one of those who hear
     * it has no such function. */
    bool (*pwm)(nh_part *p, void *state, int pin, const nh_pulses *pulses);
    /* It has pwm() only in the small form of a device. The full run is what that is judged by, so there such a model
     * goes on looking at each edge: a mistake in the short way would else be made by both. */
    bool pwm_if_small;

    /* The outside world types into a terminal. All bytes of a text come at the
     * same moment; how fast they go on is up to the model. A scenario can `send`
     * to parts of the harness whose model has this, and to no others. */
    void (*console)(nh_part *p, void *state, uint8_t byte);

    /* A packet has come through the air, see nh_radio(). */
    void (*radio)(nh_part *p, void *state, const uint8_t *bytes, size_t length);

    /* What a person would see on this display now. The size may not change: it is
     * asked for once at power-up, and a display that is off is black. All pixels are
     * black to begin with. */
    void (*frame)(nh_part *p, const void *state, nh_frame *out);
    /* What its driver writes with. A scenario can `expect` a text of a display that has this: the runtime finds
     * the letters among the pixels, at any place and in any size. */
    const nh_font *font;
} nh_model;

/* ---------------------------------------------------------------- services */

nh_time nh_now(const nh_part *p);

/* Ask for one wake() at time t. A part has a single wake-up: a new call
 * replaces the earlier one, NH_NEVER cancels it. A model that waits for several
 * things keeps its own list and asks for the earliest. A time that is not in
 * the future means: now, once this callback has returned. */
void nh_wake_at(nh_part *p, nh_time t);

/* Output stage of a digital pin, with the pin's own drive resistance to its
 * supply or to ground. An open-drain pin lets go at NH_HIGH as at NH_Z. */
void nh_drive(nh_part *p, int pin, nh_out out);
/* Internal pull resistor: NH_HIGH pulls up, NH_LOW pulls down. */
void nh_pull(nh_part *p, int pin, nh_out pull);

/* Logic level at the input cell, and the true voltage against ground. */
bool nh_level(nh_part *p, int pin);
double nh_volts(nh_part *p, int pin);
/* Volts times seconds since the run began. The difference between two moments over the time between them is the mean,
 * as a converter gives it that integrates for all of a conversion. */
double nh_volt_seconds(nh_part *p, int pin);
/* For a model that looks at a voltage again and again, though it is far from where anything would happen: asks for a
 * wake() when this pin has moved by so many V from where it is now. That wake() ends what was asked for all pins of the
 * part; one that nh_wake_at() has asked for does not. False: the circuit cannot tell, or shall not, as in `Exact`, and
 * the model has to go on looking. */
bool nh_call_when(nh_part *p, int pin, double volts);
/* Whether the net of the pin leads to another pin. An input at which nothing is hangs between the levels. */
bool nh_wired(const nh_part *p, int pin);

/* For an input of a chip that sleeps so deeply that the current through its input stage counts, and only then:
 * whether this input hangs between the levels as things stand now, because nothing holds its net (less than 20 Mohm
 * to anywhere), or because what holds it does so there. The report of the run names such a pin, S031. False as well
 * where something is on the net of which nothing says what it does there. */
bool nh_hangs(nh_part *p, int pin);

/* Current this part draws from a supply pin to its ground, until changed. What
 * its outputs deliver comes on top by itself. */
void nh_load(nh_part *p, int pin, double amps);

/* ------------------------------------------------------------- transfers
 *
 * A message goes to every port that speaks the same and is reached: from the output of the one
 * who sends, through resistors, coils, switches and transistors, to the inputs of the others. The
 * runtime works out from the circuit which level each of them sees while the line is at rest and
 * while it is not, and how late the edges come. Who sees no difference hears nothing, who
 * sees it upside down or too late hears nonsense with NH_BAD, and so does a serial port that
 * listens at another rate. The voltage of the net stays that of the line at rest.
 *
 *   interface  roles          one end sends at      hears at
 *   uart       tx rx          tx                    rx
 *   half       data           data                  data
 *   rs485      a b            both, by nh_pass()    both
 *   can        tx rx          tx; a transceiver rx  rx; a transceiver tx
 *   canbus     h l            both, by nh_pass()    both
 *   usbfs      dp dm          both                  both
 *   spi        sck mosi miso cs
 *   i2s        bck play record ws
 *
 * Resistors that pull at DP or DM, a reset, which is both of them low, and what a hub or a
 * suspended device does are not messages: nh_drive(), nh_tune() and nh_level() are for that.
 *
 * A transceiver may have an output stage of switches in its `model`, so that the pair has its voltage while it
 * rests. For what a message meets on its way the runtime puts a stage of its own in place of the switches at a pair
 * that the part drives.
 *
 * `uart` and `half` understand each other. A pin declared as input never sends and one declared
 * as output never hears, whatever its role is called.
 *
 * A port has room for NH_QUEUE messages, the one on the wire included; more are a mistake of the
 * model, which waits for sent(). On `canbus`, and on `can` behind a transceiver, a message waits
 * until the bus is free, and the lowest identifier goes first. Elsewhere it begins when the last
 * one of this port is over, and two at a time that reach the same port damage each other. */
#define NH_QUEUE 2
void nh_send(nh_part *p, int port, const nh_msg *m);
/* Whether another nh_send() would find room. */
bool nh_can_send(nh_part *p, int port);
/* Whether what is sent here would come to a port that takes messages or passes them on, switched off or not. For what
 * may stand opposite a model that knows edges only, and then has to make them. */
bool nh_hearing(nh_part *p, int port);
/* Whether a transceiver or the like would pass on what is sent here: those take messages only. For a
 * model that makes its edges itself wherever it can. */
bool nh_passed_on(nh_part *p, int port);
/* Whether the bits of a character show at the output of this serial port at the moment. What the wires do meanwhile is
 * no level that lasts, and what the model drives there holds from the end of the character on. */
bool nh_shows(nh_part *p, int port);

/* What the receiver of a port is set to: bit_ps, fast_ps, bits and flags. NULL: it is off.
 * Until this is called it takes what comes, whatever its rate. On CAN one that is set to another
 * rate, or without NH_FD when a frame has it, destroys the frame for all, as it does in
 * reality, unless it is NH_SILENT or NH_PASSIVE. A serial receiver that comes on in the middle of a character
 * makes of the rest of it what a real one does, see NH_FROM_LOW. On an SPI target `bits` is the length of its
 * words and `flags` its mode; it says a fault if the controller uses another. */
void nh_listen(nh_part *p, int port, const nh_msg *as);

/* For spi() of a target. When the word that has just come was on the wire, and how long a bit of it was; when cs has
 * just gone low both times are now and bit_ps is 0. A controller may send several words of the target in one of its
 * own, so that they come at the same moment: these times tell them apart. */
typedef struct nh_when {
    nh_time from, until;
    uint32_t bit_ps;
} nh_when;
nh_when nh_when_of(nh_part *p, int port);
/* What this call of spi() returns is not there before `when`: each bit of the next word that begins earlier reads as it
 * is in `before`. The model says the fault itself, when that word has come and nh_when_of() shows it too early. */
void nh_answer_from(nh_part *p, int port, nh_time when, uint32_t before);

/* For what joins two wires: a transceiver, a buffer, an isolator. As long as this is on, what
 * comes in at port `from` goes out at port `to`, `delay` later and without waiting for its end;
 * nothing is heard of it here. An rs485 port drives its wires, and so hinders others, as long as
 * something is passed on to it. Off after power-up. A change leaves the pin of `to` free or at rest; to
 * say the same again changes nothing, whatever the model has driven there since. */
void nh_pass(nh_part *p, int from, int to, nh_time delay, bool on);

/* The peripherals of a microcontroller are ports whose pins the firmware chooses. Their numbers
 * are NH_CHIP_PORT and those behind it, which their model gives out itself. `pins` are in
 * the order of the roles above, NH_NOWHERE for one that is not connected; a controller of SPI
 * leaves out cs, which is an ordinary output. On I2S that is
 * the controller, and so is a port in a package whose bck is an output. NH_NO_PORT takes a port away, with what it
 * was sending. */
typedef enum { NH_NO_PORT, NH_UART, NH_HALF, NH_RS485, NH_CAN, NH_CANBUS, NH_SPI, NH_USBFS, NH_I2S } nh_wire;
#define NH_CHIP_PORT 64
#define NH_CHIP_PORTS 32
#define NH_NOWHERE (-1)
void nh_attach(nh_part *p, int port, nh_wire kind, const int pins[4]);

/* A character at 8N1, and a word of SPI, as messages; and the number in one of them. */
static inline uint32_t nh_value(const nh_msg *m) {
    return m->data[0] | (uint32_t)m->data[1] << 8 | (uint32_t)m->data[2] << 16 | (uint32_t)m->data[3] << 24;
}
/* The left (0) or right (1) half of a frame of I2S, and a frame with these two. */
static inline uint32_t nh_sample(const nh_msg *m, int right) {
    const uint8_t *d = m->data + 4 * right;
    return d[0] | (uint32_t)d[1] << 8 | (uint32_t)d[2] << 16 | (uint32_t)d[3] << 24;
}
static inline nh_msg nh_sound_frame(uint32_t left, uint32_t right, int bits, uint32_t bit_ps) {
    nh_msg m = {.bit_ps = bit_ps, .bits = (uint8_t)bits, .length = 8};
    for (int i = 0; i < 4; i++) {
        m.data[i] = (uint8_t)(left >> 8 * i);
        m.data[4 + i] = (uint8_t)(right >> 8 * i);
    }
    return m;
}
static inline nh_msg nh_spi_word(uint32_t value, int bits, uint32_t bit_ps, uint8_t flags) {
    return (nh_msg){.bit_ps = bit_ps,
                    .flags = flags,
                    .bits = (uint8_t)bits,
                    .data = {(uint8_t)value, (uint8_t)(value >> 8), (uint8_t)(value >> 16), (uint8_t)(value >> 24)}};
}
static inline nh_msg nh_character(uint8_t byte, uint32_t bit_ps) {
    return nh_spi_word(byte, 8, bit_ps, 0);
}

/* From now on this output is high for the share `duty`, 0 to 1, of each period, in its middle, as
 * a timer does that counts up and down. Another duty at the same frequency counts from the next
 * period on, or from this one if it has just begun; outputs that begin at the same moment stay in step.
 * nh_drive() on the pin ends it.
 * Where everybody on the wire has pwm(), they are told, and the net rests at low, or at high with
 * a duty of 1; elsewhere there are edges. */
void nh_pwm(nh_part *p, int pin, double hertz, double duty);
/* The same with the pulse at both ends of the period and the pause in its middle: with 1 - duty this is
 * the opposite of nh_pwm(), for the lower switch of a half bridge. */
void nh_pwm_around(nh_part *p, int pin, double hertz, double duty);
/* Whether they would be told, so that a model whose own edges are better than these can put them out
 * itself. It stays so as long as the device is the same. */
bool nh_pulses_heard(nh_part *p, int pin);
/* Something has changed for the part that hears a pulse train at this input: its pwm() is asked anew
 * when the next period begins. Until then there are edges, at once if it was told of the pulses so far. */
void nh_pulses_again(nh_part *p, int pin);

/* Two n-channel transistors between a supply and something, with a coil or a motor at their middle,
 * whose gates this part drives. Where nobody has to see every edge the circuit takes the mean over a
 * period and needs to be told only how they switch. First the upper one, then the lower one. */
typedef struct nh_half {
    double hertz;                    /* 0: that is over, and the voltages at the gates count again */
    double on[2];                    /* share of a period for which each gate is driven high: that of the
                                      * upper one in the middle, that of the lower one around both ends */
    double volts[2];                 /* between gate and source while it is driven high */
    double up_amps[2], down_amps[2]; /* the most that the driver gives and takes; 0: no such limit */
    double up_ohms[2], down_ohms[2]; /* in series with that, in the driver */
} nh_half;

/* `high` and `low` are the pins that lead to the gates, directly or through one resistor. What is
 * left of the period is the time for which both are low, half of it at each edge. Meanwhile this
 * part keeps both gates low, and draws nh_half_now.coulombs for each period from what feeds
 * them. A call with other values counts at once. It ends with the supply of the part.
 *
 * False: nothing has changed, both have to be switched edge by edge. It is so in `exact`, where the
 * middle leads to no coil or to two, has a capacitor or a digital input, where a gate meets something
 * else than resistors, where only one of the two switches, and where both would conduct at once.
 * With hertz 0 it only ends, and says whether the circuit knows the two as a pair. */
bool nh_half_bridge(nh_part *p, int high, int low, const nh_half *how);

/* What is to be seen in the middle of the pulses, where the ripple is zero. The voltages of the
 * pins are means over the period. */
typedef struct nh_half_now {
    double amps;        /* out of the middle */
    double drop[2];     /* from drain to source of each one while it conducts */
    double source;      /* of the lower one above ground while it conducts */
    double coulombs[2]; /* that each gate takes in a period */
} nh_half_now;
/* Of a pair that nh_half_bridge() has accepted. */
void nh_half_bridge_now(nh_part *p, int high, nh_half_now *now);

/* ----------------------------------------------------------------- shafts
 *
 * The pin of a `shaft` port turns. All on one net have the same angle; torques, moments of inertia and
 * friction add up. Angles are in rad and are counted on over full turns, positive ones are the
 * same way round for all. What a part says about its shaft holds until it says otherwise, and
 * ends when its supply goes: one that has no supply says it in power().
 *
 * What a part gives to its shaft, torque times the way turned less its own friction, is no heat in it: that is what it
 * takes from the circuit less this.
 *
 * A stop of a joint of a machine gives way a trifle: while something runs into it the angle is up to some hundredths of
 * a degree beyond. Whoever asks whether an angle is past a stop leaves that much room. */
double nh_angle(nh_part *p, int pin);
double nh_speed(nh_part *p, int pin); /* rad/s */
void nh_torque(nh_part *p, int pin, double newton_metres);
/* kg m2; N m that friction takes from any torque; N m per rad/s. Somebody on a shaft has to
 * have a moment of inertia before anybody applies a torque. */
void nh_inertia(nh_part *p, int pin, double kgm2);
void nh_friction(nh_part *p, int pin, double dry, double viscous);
/* It cannot turn further than this. Whatever runs into a stop stays there without a bounce. */
void nh_stops(nh_part *p, int pin, double lowest, double highest);
/* What all others on this shaft have said last. For a gear, which loses a share of what it passes
 * on, and for a servo that is asked what it would do. Their friction still comes on top. */
typedef struct nh_shaft_load {
    double torque, inertia;
} nh_shaft_load;
nh_shaft_load nh_on_shaft(nh_part *p, int pin);

/* ------------------------------------------------------------------ radio
 *
 * A packet goes to every other part of the device whose model has radio(), and which is on when it
 * comes, NH_LINK_DELAY later; whoever is off then never hears of it. The air has no distances,
 * no walls and no collisions, and it loses nothing: what of that a model needs, it does itself. The
 * devices of a chain do not hear each other. nh_net.h says what the packets of a network look like. */
#define NH_RADIO_BYTES 2048
void nh_radio(nh_part *p, const void *bytes, size_t length);

/* Current through one of this part's own circuit elements, from its first terminal to its second,
 * of a transistor from drain to source or collector to emitter,
 * of a regulator, an amplifier and the middle of a bridge out of it, of a motor into phase u. `element` is
 * ELEMENT_<name>. */
double nh_amps(nh_part *p, int element);
/* H: the coil that one of this part's own bridges drives, 0 if there is none or if it is a motor. A chip that compares
 * the current itself need not know it. A model that looks once in a period does, to say when the current gets there. */
double nh_henries(nh_part *p, int element);

/* Current value of a knob, an instance parameter, or the air temperature. A
 * stimulus called `temperature` follows the ambient until something sets it. */
double nh_stimulus(nh_part *p, int index);
double nh_param(nh_part *p, int index);
double nh_ambient(nh_part *p);
/* What a part knows of itself and no circuit shows: how warm the mat of a heater is, C. It holds until
 * the next one. Reports have the last, the lowest and the highest, for a list of faults to compare them
 * with what the source promises. */
typedef enum { NH_TEMPERATURE } nh_quantity;
void nh_tell(nh_part *p, nh_quantity what, double value);
/* Firmware has taken a pin away from the debugger, or given it back. Any reset gives it back too, see
 * nh_core_reset(). The judge warns if it is gone at the end and went so soon after the start that no debugger gets in.
 */
void nh_debugger_off(nh_part *p, int pin, bool off);
/* Firmware has given a pin another level in the register of the outputs, but the pin is none: nothing happens outside.
 * `shows`: it has become an output, or a peripheral has it; then all is well until the next reset. The judge names the
 * pins to which only the first has happened. A write that changes several levels sets a port up, as operating systems
 * do when they start, and is not told. */
void nh_level_set(nh_part *p, int pin, bool shows);
static inline bool nh_switches_one(uint32_t changed) {
    return changed && !(changed & (changed - 1));
}
/* An erase of flash or a write of an EEPROM begins: `bytes` from `at` on are worn once more, and the datasheet promises
 * that they take `cycles` of these. The judge warns if this goes on so often that they are worn out too early. */
void nh_wears(nh_part *p, uint32_t at, uint32_t bytes, double cycles);
/* Which device of a chain this is, from 0. For what the factory writes into every
 * chip differently; nothing on a board can know its place. */
int nh_node(const nh_part *p);
/* A number that hangs on the name of the part and on its device, the same in every run: for noise that two chips of
 * one kind do not have in common. */
uint64_t nh_which(const nh_part *p);

/* Change a parameter of one of this part's own circuit elements, e.g. close a
 * switch: nh_tune(p, ELEM_SW_CLOSED, 1). */
void nh_tune(nh_part *p, int param, double value);
/* Moves such a parameter by so much from what it has from outside: from the design, the spread of its
 * kind or a fault in the part. With 0 it has exactly that again, which nh_tune() cannot give back. */
void nh_lean(nh_part *p, int param, double by);
/* What such a parameter has from outside, whatever the part has made of it. */
double nh_given(nh_part *p, int param);

/* A terminal shows one received byte to the outside world. A scenario can
 * `expect` a text from parts of the harness whose model calls this, in its own
 * file or in one that it includes. In a chain of devices the byte reaches the next
 * one's console() NH_LINK_DELAY later. */
void nh_console(nh_part *p, uint8_t byte);
#define NH_LINK_DELAY (100 * NH_US)

/* What a converter has made of the voltage at `pin`, in the steps in which firmware reads it, `most` at most. The model
 * goes on with what comes back: the same number, or, for somebody who asks what one step more or less makes of a
 * program, the one beside it. Kept only if somebody asked for it, who compares two simulations: numbers of a converter
 * that does not call this have to be equal there to the last digit. */
uint32_t nh_converted(nh_part *p, int pin, uint32_t code, uint32_t most);
/* The same of a result that has a sign, from `least` to `most`. */
static inline int32_t nh_converted_from(nh_part *p, int pin, int32_t code, int32_t least, int32_t most) {
    return (int32_t)nh_converted(p, pin, (uint32_t)code - (uint32_t)least, (uint32_t)most - (uint32_t)least) + least;
}
/* The same of one with more digits than its noise leaves: `noise` steps count as one. */
static inline int32_t nh_converted_within(nh_part *p, int pin, int32_t code, int32_t least, int32_t most,
                                          double noise) {
    double steps = noise > 1 ? noise : 1;
    uint32_t seen = (uint32_t)(((double)code - least) / steps), last = (uint32_t)(((double)most - least) / steps);
    double told = code + steps * ((double)nh_converted(p, pin, seen, last) - seen);
    return told < least ? least : told > most ? most : (int32_t)told;
}

/* Log lines. A fault is something the real part would not forgive, such as a
 * command sequence the datasheet forbids; it fails the scenario. The same
 * text is reported once, and of the different ones that one `format` makes the first four; the rest is counted. */
void nh_note(nh_part *p, const char *format, ...) __attribute__((format(printf, 2, 3)));
/* The same, but each `format` only once in the life of a device: for what goes on and on. */
void nh_note_once(nh_part *p, const char *format, ...) __attribute__((format(printf, 2, 3)));
void nh_fault(nh_part *p, const char *format, ...) __attribute__((format(printf, 2, 3)));

#endif
