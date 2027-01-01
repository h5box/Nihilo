/* The box at the window.
 *
 * It moves only while the box on the wall says so ten times a second, and only as long as it believes its own
 * angle. A window that closes and meets something stops and goes back 5 degrees by itself, also in the last two
 * centimetres, which it goes in short pushes with a look after each of them. When it lies on its frame it takes the
 * gear off once more and looks whether something springs up beneath it.
 *
 * NO_HAND, NO_THIN, NO_SPRING, NO_TIMEOUT, NO_END, NO_MAGNET, NO_FIELD, NO_SLIP, NO_STUCK, NO_WAY, NO_REACH and
 * NO_FOREIGN take one protection out each; they exist to see the scenarios fail. */
#include "as5600_drv.h"
#include "board.h"
#include "hal.h"
#include "i2c_memory_drv.h"
#include "link.h"

#define ENCODER 0x36
#define MEMORY 0x50

/* Angles are counted in steps of the encoder, 4096 for a turn. 1 degree is 11.4 steps and 10.5 mm at the front edge. */
#define STEPS(tenths) ((tenths) * 4096 / 3600)

enum {
    TICK_MS = 4,
    /* So often it reads the encoder: in 8 ms the window turns by 0.1 degrees, and at rest it need not hurry. */
    LOOK_MS = 8,
    LOOK_AT_REST_MS = 20,
    /* So long a motion begins with all that the motor has, which only brings its own rotor to speed (a time constant of
     * 22 ms): the window goes on by 1 mm, and the bridge need not cut the current into pulses for a tenth of a second.
     */
    KICK_MS = 24,
    /* 40 degrees less 2 that the encoder may be wrong by between here and closed (its datasheet: 1 at any angle), less
     * 0.8 for magnets that sit 1 mm beside its middle, and less 0.2 that the motor runs on. */
    OPEN_AT = STEPS(370),

    /* From here on, 20 mm at the front edge, it closes in short pushes with all that the motor has. After each of them
     * the rotor stands again, so whatever is in the way gets the weight of the window and what two pushes wind the gear
     * up to, but not the swing of the rotor. In 32 ms the weakest motor still turns a cold gear by 1.5 steps; one that
     * comes further than 2 steps gets shorter ones, so that every motor ends on the frame with some 3 Nm, 5 N at the
     * front edge. */
    NEAR = 22,
    PUSH_MS = 32,
    PUSH_FIRM_MS = 48,
    PUSH_LEAST_MS = 20,
    PAUSE_MS = 36,
    /* What holds the window up by more than this is not its frame: 3 steps are 2.8 mm at the front edge. */
    TOUCHES = 2,
    /* So high above its frame, 5 mm, a rubber seal may carry the window until the gear bears on it. */
    ON_SEAL = 6,
    /* So far below the closed of the set-up run may it lie: half of the 3 mm of a seal that has settled, and what heat
     * and cold do to the angle. Further down, a third of a degree, the magnets have turned on the hinge. */
    SETTLED = -4,
    /* So many pushes may the play of the gear take, some 5 degrees of it, before the frame bears the motor. */
    PLAY_PUSHES = 32,
    /* Three pushes back take the gear off the frame again, some 8 steps of the rotor. Then the window lies there by its
     * own weight: on a bare frame it has not moved, a seal has sprung up as far as at the set-up run, and a towel
     * further. */
    BACK_PUSHES = 3,
    /* No seal springs up by more, 4 mm at the front edge. */
    SPRINGS = 4,
    /* The gear holds a window that rests, but for its play: by 3 degrees of that and its spring the wind may move it.
     */
    SLIPS = STEPS(45),
    /* The rotor of a motor that turns freely needs so long for 5 degrees of play, in the cold too: 9 degrees a second.
     */
    PLAY_MS = 700,
    /* With all that the bridge gives, a motor that turns freely takes 150 mA, in the cold up to 270, and one that is
     * held takes 600 and more, on the hottest day too. */
    HELD_MA = 450,
    /* The bridge itself ends at 0.94 A, 1.05 with the worst pieces. More than this comes from another supply that
     * touches a wire of the motor. */
    FOREIGN_MA = 1400,
    /* A motor that is shorted stands within some 20 ms, so after this the bridge may let go of it. */
    STANDS_MS = 200,
    ASK_MS = 8,
    /* Nobody asks a window at rest to move again for less than this. */
    SLACK = STEPS(12),
    BACK = STEPS(50),
    /* The set-up run closes the window by 15 degrees and the 2 of its first pull, and no further: with the wires of the
     * motor changed over it would open it. From wider open it takes several runs. */
    REACH = STEPS(170),
    NOTICEABLE = 3,

    FEED_LOW_MV = 16000,
    FEED_GOOD_MV = 18500,
};

#define PLACES 3 /* so often at the very same place is no accident */

typedef enum {
    REST = LINK_STILL,
    OPENING = LINK_OPENING,
    CLOSING = LINK_CLOSING,
    BACKING = LINK_BACKING,
    SHOWN = LINK_SETTING_UP
} motion;

/* What the set-up run has found out, as it lies in the EEPROM. `springs`: so far the frame lifts the window when the
 * gear lets go of it, 0 without a seal. */
typedef struct {
    uint8_t mark, flags, zero_low, zero_high, springs, check;
} record;
enum { MARK = 0x4f, UPWARDS = 0x01, FEEBLE = 0x02 };

static record known;
static bool set;      /* `known` is worth something */
static bool doubt;    /* the last time it went the wrong way */
static bool proved;   /* since it has its supply it has gone the right way once */
static uint16_t raw;  /* of the encoder */
static int32_t angle; /* above closed, in steps */
static bool angle_good;
static uint8_t misses; /* readings in a row that failed or jumped */
static bool no_chip;   /* the encoder does not answer */
static bool odd_field; /* it does, and says that its magnets are too weak or too strong for it */
static bool jumped;    /* it was blind, and sees again, but another angle */
static bool slipped;   /* the magnets are not where they were at the set-up run */
static int32_t amps_ma, feed_mv;

static motion moving;
static uint8_t fault;
static uint8_t order = LINK_STOP;
static uint32_t heard_at;
static bool heard_ever;

static uint32_t began;   /* this motion */
static uint32_t gone_on; /* the last time that it had come NOTICEABLE steps further */
static int32_t gone_to;
static int32_t began_at; /* the angle at which this motion began */
static int32_t usual;    /* what the motor takes while nothing is in the way, in mA x 256 */
static uint8_t too_much;
static int32_t goal;
static int32_t dropped; /* so far the angle has gone down while the motor rested, since the window lay on its frame */

static bool full;   /* the bridge may give all it has, and not only the gentle current */
static bool asking; /* it does for a moment, to tell a motor that is held from one that turns */
static uint32_t asked_at;

/* The last two centimetres. */
static bool landing, pushing, moved_well;
static uint8_t push_ms;
static bool shut;        /* it lies on its frame */
static uint32_t turn_at; /* this push or this pause began */
static uint8_t pushes;   /* since it landed, or since it was made firmer */
static uint8_t on_frame; /* pushes that did not move it any more */
static uint8_t heavy;    /* pushes in a row, above the frame, that something soft stood against */
static uint8_t back;     /* pushes back that are still to come */
static bool looked;      /* they are done, and nothing has sprung up */
static int32_t pressed;  /* the angle before them */
static int32_t seat;     /* where the window lay the last time, below the closed of the set-up run: 0 to SETTLED */
static int32_t felt;     /* the angle after the last push */
static int32_t last_way; /* how far the last push brought it */
static int32_t push_ma;  /* what the motor took at its end */
static int32_t free_ma;  /* the least that it took so in pushes of the same length, or 0 */
static int32_t met_at;   /* where something was in the way the last time */
static uint8_t met;      /* times in a row, there */

static uint8_t phase; /* of the set-up run */
static uint16_t shown_raw;
static int32_t sought; /* so far the set-up run has come */
static bool shown_done;
static uint32_t recalled_at;

static bool pulled;       /* since it was shorted the last time */
static bool shorted;      /* the motor, until it stands */
static uint32_t short_at; /* since then */
static int32_t stood;     /* the angle then */
static bool foreign;      /* the last pull ended because another supply touched the motor */

static int kick;         /* the way in which a motion has just begun, or 0 */
static bool kick_strong; /* what it goes on with */
static uint32_t kick_at;

static void pull(int way, bool strong) {
    /* Released, the divider allows 0.94 A; held low, 0.39 A. */
    full = strong;
    asking = false;
    if (way) {
        pulled = true;
        foreign = false;
    }
    hal_pin_write(BOARD_GENTLE, strong);
    hal_pin_write(BOARD_PULL_OPEN, way >= 0);
    hal_pin_write(BOARD_PULL_SHUT, way <= 0);
}

static void pull_from_rest(int way, bool strong, uint32_t now) {
    kick = way;
    kick_strong = strong;
    kick_at = now;
    pull(way, true);
}

static void ease(uint32_t now) {
    if (kick && now - kick_at >= KICK_MS) {
        pull(kick, kick_strong);
        kick = 0;
    }
}

static void let_go(void) {
    kick = 0;
    hal_pin_write(BOARD_PULL_OPEN, false);
    hal_pin_write(BOARD_PULL_SHUT, false);
}

/* Shorts the motor until it stands. Then the gear holds the window, and the bridge lets go: a wire of 3.3 or 5 V that
 * touches a screw of the motor would find a way to ground through it, with 4 A and more. If the wind turns the gear all
 * the same, the motor is shorted again, but not while such a wire may still be there: a motor that was let go of runs
 * on by half a degree. */
static void brake(void) {
    uint32_t now = hal_millis();
    int32_t gone = angle - stood;
    if (pulled || gone >= NOTICEABLE || gone <= -NOTICEABLE) {
        pulled = false;
        shorted = true;
        short_at = now;
        stood = angle;
    }
    if (foreign || now - short_at >= STANDS_MS)
        shorted = false;
    if (shorted) {
        kick = 0;
        pull(0, true);
    } else {
        let_go();
    }
}

static void rest(uint8_t why) {
    brake();
    moving = REST;
    if (why)
        fault = why;
}

static void land(uint32_t now) {
    brake();
    landing = true;
    pushing = moved_well = false;
    push_ms = PUSH_MS;
    turn_at = now;
    pushes = on_frame = heavy = back = 0;
    looked = false;
    free_ma = 0;
}

static void push_for(uint8_t ms) {
    push_ms = ms;
    free_ma = 0;
}

static void set_off(motion how, uint32_t now) {
    moving = how;
    began = gone_on = now;
    gone_to = began_at = angle;
    usual = 0;
    too_much = 0;
    landing = shut = false;
    if (how == CLOSING && angle <= NEAR) {
        land(now);
    } else if (how == CLOSING) {
        pull_from_rest(-1, false, now);
    } else if (how == BACKING) {
        /* The gear is still wound up, and what is in the way may give way at any moment: not with all it has. */
        kick = 0;
        pull(1, set && (known.flags & FEEBLE));
    } else {
        pull_from_rest(1, set && (known.flags & FEEBLE), now);
    }
}

typedef enum { NOT_YET, TURNS, HELD } rotor;

/* Is the motor held, or does it turn while the angle stands? With the gentle current nobody can tell: the bridge cuts
 * it into pulses, and what is left of 390 mA in their mean is what a free motor takes. So for 8 ms it gives all it has.
 * A motor that is held then takes three times as much at once, one that turns no more than before, for its own voltage
 * stands against it. The rotor is heavy: it hands on no more than 0.2 Nm of so short a pull. */
static rotor ask(uint32_t now) {
    if (!full && !asking) {
        /* Once in 60 ms is enough. */
        if (now - asked_at >= 60) {
            asking = true;
            asked_at = now;
            hal_pin_write(BOARD_GENTLE, true);
        }
        return NOT_YET;
    }
    if (asking) {
        if (now - asked_at < ASK_MS)
            return NOT_YET;
        asking = false;
        hal_pin_write(BOARD_GENTLE, false);
    }
    return amps_ma > HELD_MA ? HELD : TURNS;
}

static int32_t mean(hal_adc in) {
    uint32_t sum = 0;
    for (int i = 0; i < 8; i++)
        sum += hal_adc_read(in);
    return (int32_t)(sum / 8);
}

static int32_t above_closed(uint16_t at) {
    int32_t d = (int32_t)at - (known.zero_low | known.zero_high << 8);
    if (!(known.flags & UPWARDS))
        d = -d;
    d &= 4095;
    return d > 2048 + 1024 ? d - 4096 : d;
}

static void measure(uint32_t now) {
    static uint32_t read_at, looked;
    static bool magnet = true, was_blind;
    static uint8_t agree;    /* readings in a row of which each is near the one before */
    static uint16_t trusted; /* the last one before it was blind */
    /* 0.28 ohm: 3300 mV are 11786 mA. */
    amps_ma = mean(BOARD_CURRENT) * 11786 / 65536;
    feed_mv = mean(BOARD_FEED) * 33 * 11 / 655;
    if (angle_good && now - read_at < (moving == REST ? (uint32_t)LOOK_AT_REST_MS : LOOK_MS))
        return;
    read_at = now;
    /* A magnet that spins as fast as this loop, or a whole number of times faster, would seem to stand. */
    static bool late;
    late = !late && !angle_good;
    if (late)
        hal_sleep_ms(1);

    uint16_t is = raw;
    bool good = as5600_read(BOARD_BUS, ENCODER, &is) == 0;
    if (good && now - looked >= 40) {
        looked = now;
        /* Below 30 and above 90 mT at the chip its maker promises no angle any more. Five times in a row, 0.2 s. */
        static uint8_t odd;
        int found = as5600_check(BOARD_BUS, ENCODER);
        magnet = found >= 0 && found != AS5600_NO_MAGNET;
        if (found == AS5600_WEAK || found == AS5600_STRONG)
            odd = odd < 5 ? (uint8_t)(odd + 1) : 5;
        else if (odd)
            odd--;
#ifndef NO_FIELD
        odd_field = odd == 5 || (odd_field && odd);
#endif
    }
    no_chip = !good;
#ifndef NO_MAGNET
    good = good && magnet;
#endif
    int32_t jump = (int32_t)((is - raw) & 4095);
    if (jump > 2048)
        jump -= 4096;
    /* In 8 ms the window turns by one step. 2 degrees are a reading that nobody has to believe at once. */
    bool near = jump <= STEPS(20) && jump >= -STEPS(20);
    if (!angle_good) {
        /* It believes the first reading after power-up, but once it was blind only five that agree: a magnet that
         * spins gives one good reading now and then, and never five. */
        agree = !good ? 0 : near ? (uint8_t)(agree + 1) : 1;
        raw = is;
        if (agree >= (was_blind ? 5 : 1)) {
            angle_good = true;
            misses = 0;
            /* While it was blind the motor stood. What has moved then is not the window. */
            int32_t off = (int32_t)((raw - trusted) & 4095);
            jumped = was_blind && off > STEPS(15) && off < 4096 - STEPS(15);
        }
    } else if (good && near) {
        raw = trusted = is;
        misses = 0;
    } else if (++misses >= 5) {
        angle_good = false;
        was_blind = true;
        agree = 0;
    }
    if (set || moving == SHOWN)
        angle = above_closed(raw);
}

static void remember(void) {
    known.mark = MARK;
    known.check = link_check((const uint8_t *)&known, sizeof known - 1);
    record back = {0};
    i2c_memory_write(BOARD_BUS, MEMORY, I2C_MEMORY_M24C02, 0, (const uint8_t *)&known, sizeof known);
    set = i2c_memory_read(BOARD_BUS, MEMORY, I2C_MEMORY_M24C02, 0, (uint8_t *)&back, sizeof back) == 0 &&
          back.mark == MARK && back.check == known.check && back.zero_low == known.zero_low &&
          back.zero_high == known.zero_high && back.flags == known.flags;
}

static void recall(void) {
    recalled_at = hal_millis();
    set = i2c_memory_read(BOARD_BUS, MEMORY, I2C_MEMORY_M24C02, 0, (uint8_t *)&known, sizeof known) == 0 &&
          known.mark == MARK && known.check == link_check((const uint8_t *)&known, sizeof known - 1);
}

typedef enum { GOING_ON, MET, SEATED } touch;

static touch push(int way, uint32_t now) {
    pushing = true;
    turn_at = now;
    pull(way, true);
    return GOING_ON;
}

/* What holds the window up by more than this is not its frame. If the magnets have turned a little, it lies lower than
 * at the set-up run, and from the next time on so much less is allowed. */
static int32_t allowed(void) {
    return seat < -1 ? seat + 1 + TOUCHES : TOUCHES;
}

/* One more look at the last two centimetres: a push, a pause, how far did it bring the window? The current at the end
 * of a push is the same as long as the rotor turns freely, also in the play of the gear, and rises when the frame bears
 * it. Then it pushes back until the gear is off the frame, looks how far the window has come up, and presses once more.
 */
static touch feel(uint32_t now) {
    uint32_t took = now - turn_at;
    if (pushing) {
        if (took < push_ms)
            return GOING_ON;
        /* It falls by some 12 mA in a millisecond, and this loop is late by up to four. */
        push_ma = amps_ma + (int32_t)(took - push_ms) * 12;
        brake();
        pushing = false;
        turn_at = now;
        return GOING_ON;
    }
    if (took < PAUSE_MS)
        return GOING_ON;
    if (back) {
        if (--back)
            return push(1, now);
        int32_t up = moving == SHOWN ? angle - pressed : angle - known.springs;
#ifndef NO_SPRING
        if (up > (moving == SHOWN ? SPRINGS : allowed()))
            return MET;
#endif
        if (moving == SHOWN)
            known.springs = (uint8_t)(up > 0 ? up : 0);
        looked = true;
        last_way = 0;
        felt = angle;
        return push(-1, now);
    }
    int32_t way = felt - angle, both = way + last_way;
    /* So high may it lie by its own weight: on a seal, and on that no higher than at the set-up run. */
    int32_t rests = moving == SHOWN ? ON_SEAL : known.springs + allowed();
    /* A tenth more than free are 3 to 5 Nm of the gear against the frame. */
    bool bears = free_ma && push_ma > free_ma + free_ma / 10;
    heavy = bears && angle > rests ? heavy + 1 : 0;
    if (pushes && (!free_ma || push_ma < free_ma))
        free_ma = push_ma;
    if (on_frame || (pushes > 1 && both <= 1 && angle <= rests)) {
        /* The weight of the window has brought it down to its frame, or to something thin. Now the gear. The set-up run
         * has nothing yet to compare with: where the gear bears, there is closed. */
        if (bears || on_frame >= PLAY_PUSHES) {
            if (angle > (moving == SHOWN ? ON_SEAL : allowed()))
                return MET;
            /* So far down there is nothing to look for: the magnets have turned. */
            if (looked || (moving != SHOWN && angle < SETTLED))
                return SEATED;
            pressed = angle;
            on_frame = 1;
            back = BACK_PUSHES;
            return push(1, now);
        }
        if (!on_frame++ && !moved_well)
            push_for(PUSH_LEAST_MS);
    } else if (heavy == 2) {
        return MET;
    } else if (pushes > 1 && both <= 1) {
        if (moved_well || push_ms == PUSH_FIRM_MS)
            return MET;
        push_for(PUSH_FIRM_MS); /* nothing has gone well yet: it may be cold grease */
        pushes = 0;
    } else if (pushes > 1 && both >= 4) {
        moved_well = true;
        if (way > 2 && push_ms > PUSH_LEAST_MS)
            push_for(push_ms - 4);
    }
    last_way = way;
    felt = angle;
    if (pushes < 200)
        pushes++;
    return push(-1, now);
}

/* Something is in the way: back by 5 degrees, and remember where it was. */
static void back_off(uint32_t now) {
    met = met && angle - met_at <= TOUCHES && met_at - angle <= TOUCHES ? (uint8_t)(met + 1) : 1;
    met_at = angle;
    if (met > PLACES)
        met = PLACES;
    fault = met == PLACES ? LINK_SAME : LINK_HAND;
    goal = angle + BACK > OPEN_AT ? OPEN_AT : angle + BACK;
    set_off(BACKING, now);
}

/* Where closed is has to be found out again, also after a power cut. */
static void forget(void) {
    known = (record){0};
    set = doubt = false;
    seat = dropped = 0;
    i2c_memory_write(BOARD_BUS, MEMORY, I2C_MEMORY_M24C02, 0, (const uint8_t *)&known, sizeof known);
}

/* The magnets have turned on the hinge: no angle is right any more, and the 40 degrees would not be 40. */
static void slip(void) {
#ifndef NO_SLIP
    forget();
    slipped = true;
    rest(LINK_MAGNET);
#endif
}

/* The clocks of the two boxes may be 4.4 % apart, more than a UART is sure to forgive (the simulated one does). As long
 * as this one has never been asked, it listens a little slower and faster in turn. */
static void tune(uint32_t now) {
    static const int16_t off[] = {0, -LINK_BAUD / 40, LINK_BAUD / 40};
    static uint32_t since;
    static uint8_t at = 1; /* it has begun with the first of them */
    if (heard_ever || now - since < 130)
        return;
    since = now;
    hal_uart_init(BOARD_LINE, (uint32_t)(LINK_BAUD + off[at]));
    at = (uint8_t)((at + 1) % 3);
}

/* The set-up run: pulls once to find out which way the encoder counts, closes until the frame stops it, goes away from
 * it by 2 centimetres and lands once more, as it will from then on. Where that ends is closed. */
static void show(uint32_t now) {
    enum { TRY, TRY_HARDER, SEEK, AWAY, LAND };
    int32_t d = (int32_t)((raw - shown_raw) & 4095);
    if (d > 2048)
        d -= 4096;
    if (phase == SEEK) {
        if (d < NOTICEABLE && d > -NOTICEABLE) {
            if (now - gone_on > 200) {
                known.zero_low = (uint8_t)raw;
                known.zero_high = (uint8_t)(raw >> 8);
                angle = 0;
                phase = AWAY;
                began = now;
                pull(1, known.flags & FEEBLE);
            }
            return;
        }
        shown_raw = raw;
        gone_on = now;
        sought += d < 0 ? -d : d;
#ifndef NO_REACH
        if (sought > REACH) {
            shown_done = true;
            rest(LINK_UNSET);
        }
#endif
        return;
    }
    if (phase == AWAY) {
        if (angle >= NEAR) {
            phase = LAND;
            land(now);
        } else if (now - began > 3000) {
            shown_done = true;
            rest(LINK_STUCK);
        }
        return;
    }
    if (phase == LAND) {
        touch found = feel(now);
        if (found == GOING_ON)
            return;
        shown_done = true;
        rest(LINK_UNSET);
        /* Twice the same place, or it was no frame. The first time it may have lain on its seal without the gear. */
        if (found == SEATED && angle >= -ON_SEAL) {
            known.zero_low = (uint8_t)raw;
            known.zero_high = (uint8_t)(raw >> 8);
            remember();
            if (set) {
                fault = LINK_FINE;
                angle = 0;
                shut = true;
                met = 0;
            }
        }
        return;
    }
    if (d >= STEPS(20) || d <= -STEPS(20)) {
        known.flags = (uint8_t)((d > 0 ? UPWARDS : 0) | (phase == TRY_HARDER ? FEEBLE : 0));
        phase = SEEK;
        sought = 0;
        shown_raw = raw;
        gone_on = now;
        pull_from_rest(-1, false, now);
    } else if (now - began > 3000) {
        /* Neither way out: the wires of the motor changed over press the window into its frame. */
        shown_done = true;
        rest(LINK_STUCK);
    } else if (now - began > PLAY_MS) {
        rotor is = ask(now);
        if (is == HELD && phase == TRY) {
            phase = TRY_HARDER;
            pull(1, true);
        } else if (is == TURNS && phase == TRY && now - began > PLAY_MS + 300) {
            /* It turns, and the magnets do not turn with the hinge. */
            shown_done = slipped = true;
            rest(LINK_MAGNET);
        }
    }
}

/* As far as it opens. */
static int32_t widest(void) {
    return OPEN_AT + seat - dropped;
}

static void act(uint32_t now) {
    static uint32_t rested; /* it rests since then */
    static int32_t rests_at;
    static bool interrupted; /* while it went back from a hand */
    if (feed_mv < FEED_LOW_MV) {
        /* The motor would only drain what is left. */
        let_go();
        interrupted = interrupted || moving == BACKING;
        moving = REST;
        if (!fault)
            fault = LINK_WEAK;
        return;
    }
    if (fault == LINK_WEAK && feed_mv > FEED_GOOD_MV)
        fault = LINK_FINE;
    if (interrupted && feed_mv > FEED_GOOD_MV) {
        interrupted = false;
        set_off(BACKING, now);
    }
#ifndef NO_FOREIGN
    if (amps_ma > FOREIGN_MA) {
        foreign = true;
        let_go();
        shown_done = shown_done || moving == SHOWN;
        moving = REST;
        fault = LINK_STUCK;
        return;
    }
#endif
#ifndef NO_TIMEOUT
    /* Going back from a hand is the one motion that it ends without the wall: 5 degrees by its own measure. */
    if (moving != BACKING && (!heard_ever || now - heard_at > LINK_LOST_MS)) {
        rest(0);
        return;
    }
#endif
    if (order != LINK_SETUP)
        shown_done = false;
    if (!angle_good || odd_field) {
        rest(!angle_good && no_chip ? LINK_BLIND : LINK_MAGNET);
        rested = now;
        return;
    }
    if (order == LINK_SETUP) {
        rested = now;
        jumped = false;
        if (moving == SHOWN) {
            show(now);
        } else if (!shown_done) {
            /* What was known is worth nothing any more, also after a power cut in the middle of the run. */
            forget();
            slipped = false;
            fault = LINK_FINE;
            phase = 0;
            shown_raw = raw;
            set_off(SHOWN, now);
        }
        return;
    }
    if (moving == SHOWN)
        rest(0);
    if (!set) {
        rest(slipped ? LINK_MAGNET : LINK_UNSET);
        rested = now;
        return;
    }
    /* No wind and no hand turns a gear like this one by more than its play, and nothing goes below its frame: if the
     * angle does that while the motor rests, the magnets have turned and not the window. */
    if (moving != REST || now - rested < 400) {
        if (moving != REST)
            rested = now;
        rests_at = angle;
    } else if (rests_at - angle > dropped + STEPS(10)) {
        /* It has come down by itself, by less than that. Was it the wind that had lifted it, or have the magnets
         * turned? Nobody can tell, so it opens by so much less until it has lain on its frame. */
        dropped = rests_at - angle;
    }
    if (jumped || (moving == REST && now - rested >= 400 &&
                   (angle < SETTLED || angle - rests_at > SLIPS || rests_at - angle > SLIPS))) {
        jumped = false;
        slip();
        return;
    }
    if (angle < -STEPS(40) || angle > STEPS(450)) {
        rest(LINK_MAGNET);
        return;
    }
    if (moving == REST) {
        /* The wind may lift a shut window by the play of the gear, and it is still shut. */
        if (angle > SLACK)
            shut = false;
        else if (angle <= TOUCHES)
            shut = true;
    }
    if (order == LINK_STOP && moving != BACKING) {
        fault = LINK_FINE;
        rest(0);
        return;
    }
    if (fault && moving != BACKING) {
        rest(0);
        return;
    }

    if (moving == REST) {
        if (order == LINK_OPEN && angle < widest() - SLACK)
            set_off(OPENING, now);
        else if (order == LINK_CLOSE && !shut)
            set_off(CLOSING, now);
        else
            brake();
        return;
    }
    if ((moving == OPENING && order != LINK_OPEN) || (moving == CLOSING && order != LINK_CLOSE)) {
        rest(0);
        return;
    }

    int32_t further = angle - gone_to;
    if (further >= NOTICEABLE || further <= -NOTICEABLE) {
        gone_to = angle;
        gone_on = now;
    }
    uint32_t ran = now - began, stands = now - gone_on;

    /* It goes the wrong way: somebody has changed over the wires of the motor since the set-up run. 2 degrees are
     * enough to say so. The next time, and where the window is as far open as it may be, less is enough. Once it has
     * gone the right way since the supply came, it may be the wind that lifts it by the play of the gear. */
    __attribute__((unused)) int32_t way = moving == CLOSING ? began_at - angle : angle - began_at;
#ifndef NO_WAY
    if (way < -(doubt || angle > OPEN_AT ? STEPS(7) : proved ? SLIPS : STEPS(20))) {
        doubt = true;
        rest(LINK_BLIND);
        return;
    }
    if (way > STEPS(20)) {
        doubt = false;
        proved = true;
    }
#endif

    /* So long may the angle stand while the motor pulls. A feeble motor crawls near the level, and is known by its
     * current. */
    bool stuck = stands > (known.flags & FEEBLE && amps_ma > HELD_MA ? 2000u : 150u) && ran > 300;
#ifdef NO_STUCK
    stuck = false;
#endif
    /* And so long while the motor turns freely. In 150 ms the window goes on by 2 degrees, if it is only the angle that
     * stands because the magnets have come loose. When it leaves its frame, or a hand, the rotor has the play of the
     * gear before it: then it may take longer, but not so long that the window might get past its 40 degrees, 7 ms a
     * step. */
    uint32_t blind = 150;
    if (moving == BACKING || (moving == OPENING && began_at <= NEAR)) {
        int32_t room = (OPEN_AT - angle) * 7;
        blind = room > PLAY_MS ? PLAY_MS : room > 150 ? (uint32_t)room : 150;
    }

    switch (moving) {
    case OPENING:
#ifndef NO_END
        if (angle >= widest()) {
            rest(0);
            break;
        }
#endif
        if (stuck) {
            rotor is = ask(now);
            if (is == HELD)
                rest(LINK_STUCK);
            else if (is == TURNS && stands > blind)
                rest(LINK_MAGNET);
        }
        break;
    case CLOSING:
        if (landing) {
            touch found = feel(now);
            if (found == SEATED) {
                rest(0);
                shut = true;
                met = 0;
                dropped = 0;
                seat = angle < seat ? angle : seat < 0 && angle > seat ? seat + 1 : seat;
                /* The frame has let it through where it never did before. */
                if (angle < SETTLED)
                    slip();
            }
#ifndef NO_HAND
            else if (found == MET) {
#ifdef NO_THIN
                if (angle <= STEPS(8)) {
                    rest(0);
                    shut = true;
                    break;
                }
#endif
                back_off(now);
            }
#endif
            break;
        }
        if (angle <= NEAR) {
            land(now);
            break;
        }
        /* The first 150 ms belong to the rotor, which takes its time to come to speed. Then it learns what is usual,
         * fast at first and from then on so slowly (1 s) that a hand does not pass for it. */
        if (ran > 150) {
            if (!usual)
                usual = amps_ma * 256;
            too_much = amps_ma > usual * 115 / 25600 + 30 ? too_much + 1 : 0;
            usual += (amps_ma * 256 - usual) / (ran < 250 ? 8 : 256);
        }
#ifndef NO_HAND
        if (too_much >= 3 || stuck)
            back_off(now);
#endif
        break;
    case BACKING:
        if (angle >= goal) {
            rest(0);
        } else if (stuck) {
            /* Somebody holds it from above too, or the magnets do not turn with the hinge any more. */
            rotor is = ask(now);
            if (is == HELD)
                rest(0);
            else if (is == TURNS && stands > blind)
                rest(LINK_MAGNET);
        }
        break;
    default:
        rest(0);
    }
}

static void answer(void) {
    int32_t tenths = angle >= 0 ? (angle * 3600 + 2048) / 4096 : -((-angle * 3600 + 2048) / 4096);
    int32_t tens = (amps_ma + 5) / 10;
    uint8_t m[LINK_ANSWER_BYTES] = {
        LINK_ANSWER,
        moving == REST && shut && set && !slipped ? LINK_SHUT : (uint8_t)moving,
        fault,
        (uint8_t)tenths,
        (uint8_t)(tenths >> 8),
        (uint8_t)(tens > 255 ? 255 : tens),
        (uint8_t)(feed_mv / 1000),
    };
    link_send(BOARD_LINE, BOARD_TALK, m, sizeof m);
}

int main(void) {
    static link_reader reader;
    hal_pin_write(BOARD_PULL_OPEN, false);
    hal_pin_write(BOARD_PULL_SHUT, false);
    hal_pin_mode(BOARD_PULL_OPEN, HAL_OUT);
    hal_pin_mode(BOARD_PULL_SHUT, HAL_OUT);
    hal_pin_write(BOARD_GENTLE, false);
    hal_pin_mode(BOARD_GENTLE, HAL_OUT_OPEN_DRAIN);
    hal_pin_write(BOARD_TALK, false);
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_uart_init(BOARD_LINE, LINK_BAUD);
    hal_i2c_init(BOARD_BUS, 400000);
    hal_watchdog_start(200);
    hal_sleep_ms(2 * AS5600_START_MS);
    recall();
    /* Nothing has turned yet, so there is nothing to short. */
    measure(hal_millis());
    stood = angle;

    for (;;) {
        uint32_t now = hal_millis();
        bool asked = false;
        measure(now);
        tune(now);
        if (!set && moving == REST && now - recalled_at >= 500)
            recall(); /* the memory may have been out of reach */
        for (int byte; (byte = hal_uart_get(BOARD_LINE)) >= 0;) {
            if (link_take(&reader, (uint8_t)byte, LINK_ASK, LINK_ASK_BYTES)) {
                order = reader.bytes[1];
                heard_at = now;
                heard_ever = asked = true;
            }
        }
        act(now);
        ease(now);
        if (asked)
            answer();
        hal_watchdog_feed();
        while (hal_millis() - now < TICK_MS)
            hal_idle();
    }
}
