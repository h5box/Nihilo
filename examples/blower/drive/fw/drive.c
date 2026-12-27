#include "drive.h"

/* What the drive does. Every try begins at LISTEN: whoever switches it on may have done so a moment ago, and then the
 * fan still turns. */
enum {
    OFF,    /* no transistor conducts */
    LISTEN, /* the lower ones do: a rotor that turns shows itself by a current */
    CATCH,  /* it does turn: two short looks tell where it is and how fast */
    FEEL,   /* inductance */
    ALIGN,  /* resistance; and the rotor comes to a place that is known */
    PUSH,   /* a current takes it along */
    RUN,
    BRAKE,
    SHORT, /* the last turns, against the lower transistors */
    REST,  /* between two tries */
    FAILED,
};

/* A into a wire below which nothing turns */
#define STILL 1.0f
/* V for the look at the inductance: 10 A at 5 uH */
#define FEEL_VOLTS 2.0f
/* Of the flux that is added up, so much is brought back to its known size in each period: 100 of them, 2.5 ms, forget
 * an error, and a voltage that is 10 mV off turns the angle by 5 degrees at the lowest speed. */
#define PULL 0.01f
/* Hz of the model that follows the angle */
#define FOLLOW 300.0f
/* rad/s with which the speed is led, and that of its integral */
#define LEAD 60.0f
#define LEVEL 15.0f
/* A/s of the current against the magnets */
#define WEAKEN 100.0f
/* s: a rotor that swings with 1/s rad/s of the field meets as much current across as there is along */
#define CALM 3e-3f
#define TRIES 3

#if defined(__clang__) && defined(__arm__)
#pragma clang section text = ".ramcode"
#endif

/* Angle of a vector as a share of a turn, off by 1e-5 rad at the most: Hastings' polynomial for an eighth of a turn. */
static uint32_t direction(foc_ab x) {
    const float a = foc_abs(x.a), b = foc_abs(x.b), most = a > b ? a : b, least = a > b ? b : a;
    if (!(most > 0))
        return 0;
    const float r = least / most, s = r * r;
    float angle = r * (0.99997726f +
                       s * (-0.33262347f + s * (0.19354346f + s * (-0.11643287f + s * (0.05265332f - s * 0.01172120f)))));
    angle = b > a ? FOC_TAU / 4 - angle : angle;
    angle = x.a < 0 ? FOC_TAU / 2 - angle : angle;
    return foc_turn(x.b < 0 ? -angle : angle);
}

static float size2(foc_ab x) {
    return x.a * x.a + x.b * x.b;
}

static bool longer(const drive *d, float seconds) {
    return (float)d->since >= seconds * d->c.hertz;
}

static void go(drive *d, int state) {
    d->state = state;
    d->since = 0;
}

static void quiet(drive *d) {
    d->loop = (foc_loop){0};
    d->volts[0] = d->volts[1] = (foc_ab){0};
    d->duty[0] = d->duty[1] = d->duty[2] = 0;
}

static void fail(drive *d, int error) {
    d->error = error;
    go(d, FAILED);
}

/* It did not work. Dust that holds the fan may give way, so it tries again. */
static void stumble(drive *d, int cause) {
    if (++d->stumbles >= TRIES)
        fail(d, cause);
    else
        go(d, REST);
}

/* ------------------------------------------------------------------ voltage */

/* Shares of the period for a voltage. All three together may be moved without a change between the wires: half as many
 * edges meet if they stand in the middle, but the lower transistors need their time, as that is when the currents are
 * seen; so they come down when the voltage is high.
 *
 * While neither transistor conducts, the current chooses the diode: a phase that gives a current loses that time, one
 * that takes it wins it. With a small current, which turns round within a period, both happen. */
static void say(drive *d, foc_ab volts, foc_ab amps, float bus) {
    float phase[3], *duty = d->duty;
    foc_modulate(volts, bus, duty);
    foc_unclarke(amps, phase);
    const float dead = d->c.dead_s * d->c.hertz, sway = bus * d->period / (8 * d->henries);
    float high = 0;
    for (int i = 0; i < 3; i++) {
        duty[i] += dead * foc_clamp(phase[i] / sway, -1, 1);
        high = duty[i] > high ? duty[i] : high;
    }
    const float over = high > d->c.duty_most ? high - d->c.duty_most : 0;
    for (int i = 0; i < 3; i++)
        duty[i] = foc_clamp(duty[i] - over, 0, d->c.duty_most);
    d->volts[1] = d->volts[0];
    d->volts[0] = volts;
}

/* The current loop in a frame that stands at `at` when the currents are sampled and turns with `speed`. The voltage
 * counts from half a period later on and for a whole one: its middle is a period behind the sample. */
static void press(drive *d, uint32_t at, float speed, foc_dq want, foc_dq ahead, float bus) {
    const uint32_t step = foc_turn(speed * d->period);
    d->seen = foc_park(d->amps, foc_sincos(at));
    const foc_dq error = {want.d - d->seen.d, want.q - d->seen.q};
    /* What fits between the wires, less the dead time */
    d->fits = (d->c.duty_most - 2 * d->c.dead_s * d->c.hertz) * bus * 0.577350269f;
    d->got = foc_limit(foc_loop_wants(&d->loop, &d->tuning, error, ahead), d->fits);
    foc_loop_got(&d->loop, &d->tuning, d->got, ahead, foc_sincos(step));
    say(d, foc_unpark(d->got, foc_sincos(at + step)), d->amps, bus);
}

/* ------------------------------------------------------------------- looking */

/* Where the lower transistor conducts for a short time only, the amplifier behind its shunt has not settled yet when the
 * current is sampled. All three add up to nothing, and what is missing from that goes to those that are worth least. */
static foc_ab weighed(const drive *d, const float amps[3]) {
    float weight[3], all = 0, left = 0;
    for (int i = 0; i < 3; i++) {
        float x = d->duty[i] * d->duty[i];
        x *= x;
        weight[i] = 0.02f + x * x;
        all += weight[i];
        left += amps[i];
    }
    left /= all;
    return foc_clarke(amps[0] - left * weight[0], amps[1] - left * weight[1], amps[2] - left * weight[2]);
}

static void follow(drive *d, uint32_t at, float speed) {
    foc_tracker_init(&d->rotor, FOLLOW, d->period, at);
    d->rotor.speed = speed;
    const foc_angle x = foc_sincos(at);
    d->all = (foc_ab){d->c.flux * x.cos + d->henries * d->amps.a, d->c.flux * x.sin + d->henries * d->amps.b};
    d->induced = 1;
    d->doubt = 0;
}

/* While the transistors rest nothing can be seen: the magnets go on as they did. */
static void expect(drive *d) {
    foc_tracker_move(&d->rotor);
    const foc_angle x = foc_sincos((uint32_t)d->rotor.at);
    d->all = (foc_ab){d->c.flux * x.cos, d->c.flux * x.sin};
}

/* From one sample to the next the voltage was half that of the period before and half that of this one. */
static void observe(drive *d, foc_ab before) {
    const float half = 0.5f * d->period, l = d->henries;
    const foc_ab now = d->amps;
    const foc_ab rise = {half * (d->volts[0].a + d->volts[1].a - d->ohms * (now.a + before.a)),
                         half * (d->volts[0].b + d->volts[1].b - d->ohms * (now.b + before.b))};
    d->all.a += rise.a;
    d->all.b += rise.b;
    const foc_ab magnets = {d->all.a - l * now.a, d->all.b - l * now.b};
    const float back = PULL * foc_clamp(1 - size2(magnets) / (d->c.flux * d->c.flux), -4, 1);
    d->all.a += back * magnets.a;
    d->all.b += back * magnets.b;

    foc_tracker_move(&d->rotor);
    foc_tracker_correct(&d->rotor, direction(magnets));

    /* The magnets that seem to turn should also induce what they would. The flux above cannot tell: it is made to have
     * the right size, and a rotor that stands still while the sum of small errors turns looks like one that runs. */
    const float speed = d->rotor.speed;
    const foc_angle middle = foc_sincos((uint32_t)d->rotor.at - foc_turn(0.5f * speed * d->period));
    const foc_ab gain = {rise.a - l * (now.a - before.a), rise.b - l * (now.b - before.b)};
    const float across = gain.b * middle.cos - gain.a * middle.sin, due = speed * d->period * d->c.flux;
    const float share = foc_abs(due) > 0.01f * d->c.flux ? foc_clamp(across / due, -3, 3) : 0;
    d->induced += (share - d->induced) * (400 * d->period);
}

/* ------------------------------------------------------------------- running */

/* What the motor may have: as the cells, the copper and the heat allow. */
static float allowed(const drive *d, float speed, float bus) {
    const drive_config *c = &d->c;
    const float cool = foc_clamp(5 - 5 * d->warmth / (c->amps_most * c->amps_most), 0, 1);
    const float motor = (c->amps_long + (c->amps_most - c->amps_long) * cool) * d->share;
    const float spare = foc_clamp(10 * d->extra / ((c->supply_most - c->supply_long) * c->supply_s), 0, 1);
    const float full = foc_clamp((d->supply - c->volts_least) / (c->volts_full - c->volts_least), 0.2f, 1);
    const float pack = (c->supply_long + (c->supply_most - c->supply_long) * spare) * full;
    /* 3/2 of the voltage along the current, times the current, is what the cells give. */
    const float along = speed * c->flux + d->ohms * d->seen.q;
    const float cells = pack * bus / (1.5f * (along > 0.1f ? along : 0.1f));
    return motor < cells ? motor : cells;
}

static void lead(drive *d, float bus) {
    const drive_config *c = &d->c;
    const float speed = d->rotor.speed, wanted = d->wanted, kt = 1.5f * c->flux * c->poles;
    /* Faster along a ramp; slower as the air wants it. */
    const float rise = c->ramp * c->poles * d->period, ahead = speed + 0.1f * wanted;
    d->aim = d->aim + rise < wanted ? d->aim + rise : wanted;
    d->aim = d->aim > ahead ? ahead : d->aim;

    const float gain = LEAD * c->inertia / (kt * c->poles), error = d->aim - speed;
    /* What makes it faster is known beforehand, so that the integral has the air alone. */
    const float mass = d->aim < wanted ? c->ramp * c->inertia / kt : 0;
    const float most = allowed(d, speed, bus), wish = gain * error + d->charge + mass;
    const float q = foc_clamp(wish, 0, most);
    /* A current that does not come because the voltage ends must not be saved up. */
    const bool short_of = q - d->seen.q > 2 && d->got.q > 0 && error > 0;
    if (!((wish > most || short_of) && error > 0) && !(wish < 0 && error < 0))
        d->charge += gain * LEVEL * error * d->period;
    d->charge = foc_clamp(d->charge, 0, most);

    /* Where the voltage ends, a current against the magnets makes them seem weaker, and the rotor faster. */
    const bool ends = d->got.d * d->got.d + d->got.q * d->got.q > 0.94f * d->fits * d->fits && error > 0;
    d->weak = foc_clamp(d->weak + (ends ? WEAKEN : -WEAKEN) * d->period, 0, c->amps_weak);
    press(d, (uint32_t)d->rotor.at, speed, (foc_dq){-d->weak, q}, (foc_dq){0, speed * c->flux}, bus);
}

/* The energy of the fan has to go somewhere, and the cells may not take it: 12 A that turn nothing burn it in the
 * copper, and only as much of them brakes as pays for that. */
static void brake(drive *d, float bus) {
    const float most = d->c.amps_push, speed = d->rotor.speed, volts = foc_abs(speed) * d->c.flux;
    float q = 0.85f * d->ohms * most * most / (volts > 0.01f ? volts : 0.01f);
    q = q > most ? most : q;
    const float d_axis = -foc_sqrt(most * most - q * q);
    press(d, (uint32_t)d->rotor.at, speed, (foc_dq){d_axis, speed > 0 ? -q : q}, (foc_dq){0, speed * d->c.flux}, bus);
}

static bool doubtful(drive *d, float least) {
    const bool bad = foc_abs(d->rotor.speed) < least || d->induced < 0.5f || d->induced > 1.7f;
    d->doubt = bad ? d->doubt + 1 : d->doubt > 0 ? d->doubt - 1 : 0;
    return (float)d->doubt > 5e-3f * d->c.hertz;
}

/* From the frame of the push into that of the magnets, without a jump of the voltage. */
static void hand_over(drive *d) {
    const foc_angle old = foc_sincos(d->at), new = foc_sincos((uint32_t)d->rotor.at);
    d->loop.integral = foc_park(foc_unpark(d->loop.integral, old), new);
    d->loop.integral.q -= d->rotor.speed * d->c.flux;
    d->seen = foc_park(d->amps, new);
    d->aim = d->rotor.speed;
    d->charge = d->seen.q > 0 ? d->seen.q : 0;
    d->steady = 0;
}

/* ------------------------------------------------------------------ starting */

/* All lower transistors conduct, which also charges the capacitors that the upper gates live on. */
static void listen(drive *d, float bus) {
    const float amps2 = size2(d->amps), push = d->c.amps_push;
    say(d, (foc_ab){0}, (foc_ab){0}, bus);
    d->duty[0] = d->duty[1] = d->duty[2] = 0;
    if (d->since > 1 && amps2 > push * push)
        go(d, CATCH);
    else if (longer(d, 600e-6f) && amps2 < STILL * STILL)
        go(d, FEEL);
    else if (longer(d, 1))
        stumble(d, DRIVE_LOST);
}

/* The lower transistors conduct for a period, and what flows then is what the magnets have induced meanwhile. The two
 * looks are 4 periods apart, half a turn of the field at 5000 of them in a second. */
enum { FALLS = 20, APART = 4 };
static bool catch(drive *d) {
    const uint32_t k = d->since;
    d->duty[0] = d->duty[1] = d->duty[2] = 0;
    if (k == FALLS + 1)
        d->felt = d->amps;
    if (k == FALLS + 1 + APART) {
        if (size2(d->amps) < STILL * STILL) {
            go(d, LISTEN);
            return false;
        }
        const uint32_t now = direction(d->amps);
        const float turned = (float)(int32_t)(now - direction(d->felt)) * (FOC_TAU / FOC_TURN);
        const float speed = turned * d->c.hertz / APART;
        /* The current is against what the magnets have induced, and that is a quarter of a turn ahead of where they were
         * in the middle of the look. It began with the callback of the period before, a tenth of a period after the
         * sample there. */
        const uint32_t at = now + (speed > 0 ? 0x40000000u : 0xc0000000u) + foc_turn(0.45f * speed * d->period);
        if (foc_abs(speed) < d->least) {
            go(d, LISTEN);
            return false;
        }
        quiet(d);
        d->amps = (foc_ab){0};
        follow(d, at, speed);
        d->aim = speed;
        d->charge = 0;
        d->steady = 0;
        d->mute = 3;
        go(d, speed > 0 ? RUN : BRAKE);
        return false;
    }
    return k == FALLS || k == FALLS + APART;
}

/* A voltage for a period, and back: in the middle of both flows half of what the first one brings. Along each phase, so
 * that it does not matter where the magnets stand. */
static void feel(drive *d, float bus) {
    const uint32_t k = (d->since - 1) / 4, step = (d->since - 1) % 4;
    const foc_angle x = foc_sincos(k * 0x55555555u);
    const foc_ab one = {FEEL_VOLTS * x.cos, FEEL_VOLTS * x.sin};
    const foc_ab flows = {100 * x.cos, 100 * x.sin};
    if (k == 3) {
        const float amps = d->sum[0] / 6;
        const float l = amps > 0.1f ? 0.5f * d->period * (FEEL_VOLTS - d->ohms * amps) / amps : 1;
        if (l > 1e-3f) {
            stumble(d, DRIVE_LOST); /* a wire is off */
            return;
        }
        d->henries = foc_clamp(l, 1e-6f, 1e-4f);
        d->tuning = foc_tune(d->ohms, d->henries, d->period, 0.5f);
        quiet(d);
        d->got = d->seen = (foc_dq){0};
        d->swing = 0;
        d->sum[0] = d->sum[1] = d->sum[2] = d->sum[3] = 0;
        go(d, ALIGN);
        return;
    }
    if (step == 1 || step == 2)
        d->sum[0] += d->amps.a * x.cos + d->amps.b * x.sin;
    say(d, step == 0 ? one : step == 1 ? (foc_ab){-one.a, -one.b} : (foc_ab){0}, step < 2 ? flows : (foc_ab){0}, bus);
}

/* A rotor that is held by a current swings around it like a pendulum, and nothing but its bearings would stop it. What
 * the magnets induce across the current tells how fast it swings: a current against that takes the energy out. `ahead`
 * is how fast it should turn. */
static foc_dq calmed(drive *d, float amps, float speed) {
    const float across = d->got.q - d->ohms * d->seen.q - speed * d->c.flux;
    d->swing += (across - d->swing) * (2000 * d->period);
    const float against = d->swing * (CALM * amps / d->c.flux);
    return (foc_dq){amps, -foc_clamp(against, -0.6f * amps, 0.6f * amps)};
}

/* A current that stands still pulls the magnets to it, first from the side, because of two places where it would not
 * pull at all one is left then. Two sizes of it tell the resistance: what the dead time takes is the same in both. */
#define SIDE_S 0.02f
#define WHOLE_S 0.06f
#define HALF_S 0.08f
#define LOOK_S 0.01f
static void align(drive *d, float bus) {
    const float push = d->c.amps_push;
    d->at = longer(d, SIDE_S) ? 0 : 0xc0000000u;
    press(d, d->at, 0, calmed(d, longer(d, WHOLE_S) ? 0.5f * push : push, 0), (foc_dq){0}, bus);
    if (longer(d, HALF_S)) {
        const float ohms = (d->sum[0] - d->sum[2]) / (d->sum[1] - d->sum[3]);
        if (ohms > 0.4f * d->c.ohms && ohms < 2.5f * d->c.ohms)
            d->ohms = ohms;
        const foc_dq was = d->loop.integral;
        d->tuning = foc_tune(d->ohms, d->henries, d->period, 0.5f);
        d->loop.integral = was;
        d->pace = 0;
        follow(d, 0, 0);
        go(d, PUSH);
    } else if (longer(d, HALF_S - LOOK_S)) {
        d->sum[2] += d->got.d;
        d->sum[3] += d->seen.d;
    } else if (longer(d, WHOLE_S - LOOK_S) && !longer(d, WHOLE_S)) {
        d->sum[0] += d->got.d;
        d->sum[1] += d->seen.d;
    }
}

#define PUSH_S 0.11f
static void push(drive *d, float bus) {
    d->pace = foc_clamp(d->pace + d->least * d->period / PUSH_S, 0, d->least);
    d->at += foc_turn(d->pace * d->period);
    const float speed = d->rotor.speed;
    const bool alike = foc_abs(speed - d->pace) < 0.3f * d->pace && d->induced > 0.6f && d->induced < 1.5f;
    d->doubt = alike ? d->doubt + 1 : 0;
    if (d->pace >= d->least && (float)d->doubt > 3e-3f * d->c.hertz) {
        d->doubt = 0;
        hand_over(d);
        go(d, RUN);
        lead(d, bus);
        return;
    }
    press(d, d->at, d->pace, calmed(d, d->c.amps_push, d->pace), (foc_dq){0}, bus);
    if (longer(d, PUSH_S + 0.05f))
        stumble(d, DRIVE_BLOCKED);
}

/* -------------------------------------------------------------- every period */

/* What flows out of the pack, and for how long it may. */
static void account(drive *d, bool on, float volts) {
    const drive_config *c = &d->c;
    float phase[3], sum = 0;
    foc_unclarke(d->amps, phase);
    for (int i = 0; i < 3; i++)
        sum += phase[i] * d->duty[i];
    sum = on ? sum : 0;
    d->taken += (sum - d->taken) * (100 * d->period);
    d->supply += (volts - d->supply) * (500 * d->period);

    const float spare = (c->supply_most - c->supply_long) * c->supply_s;
    d->extra = foc_clamp(d->extra + (c->supply_long - d->taken) * d->period, 0, spare);
    const float heat = (on ? size2(d->amps) : 0) - c->amps_long * c->amps_long;
    d->warmth = foc_clamp(d->warmth + heat * d->period, 0, c->amps_most * c->amps_most);
    const bool low = d->supply + c->pack_ohms * d->taken < c->volts_least;
    d->empty = low ? d->empty + d->period : 0;
    d->told_amps = d->taken;
    d->told_volts = d->supply;
}

bool drive_step(drive *d, const drive_sample *now, float duty[3]) {
    const drive_config *c = &d->c;
    const float bus = now->volts > 1 ? now->volts : 1;
    const bool was_on = d->state != OFF && d->state != REST && d->state != FAILED;
    const foc_ab before = d->amps;
    d->amps = weighed(d, now->amps);
    d->since++;
    account(d, was_on, bus);

    if (d->forgive) {
        d->forgive = false;
        d->stumbles = 0;
        d->empty = 0;
        d->error = DRIVE_GOOD;
        if (d->state == FAILED)
            go(d, OFF);
    }
    float most = 0;
    for (int i = 0; i < 3; i++)
        most = foc_abs(now->amps[i]) > most ? foc_abs(now->amps[i]) : most;
    const bool wanted = d->wanted > 0;
    if (d->state != FAILED && (wanted || was_on)) {
        if (was_on && most > c->amps_trip)
            fail(d, DRIVE_AMPS);
        else if (d->refused)
            fail(d, d->refused);
        else if (d->empty > 0.1f || bus > c->volts_trip)
            fail(d, DRIVE_VOLTS);
    }

    if (d->mute)
        expect(d);
    else if (d->state == RUN || d->state == BRAKE || d->state == PUSH)
        observe(d, before);
    bool on = true;
    switch (d->state) {
    case OFF:
        on = false;
        if (wanted) {
            quiet(d);
            d->sum[0] = 0;
            go(d, LISTEN);
        }
        break;
    case LISTEN:
        listen(d, bus);
        on = d->state == LISTEN || d->state == FEEL;
        break;
    case CATCH:
        on = catch (d);
        break;
    case FEEL:
        feel(d, bus);
        break;
    case ALIGN:
        align(d, bus);
        break;
    case PUSH:
        push(d, bus);
        break;
    case RUN:
        lead(d, bus);
        if (!wanted)
            go(d, BRAKE);
        else if (doubtful(d, 0.5f * d->least))
            stumble(d, foc_abs(d->rotor.speed) < d->least ? DRIVE_BLOCKED : DRIVE_LOST);
        else if ((float)++d->steady > c->hertz)
            d->stumbles = 0;
        break;
    case BRAKE:
        brake(d, bus);
        if (wanted && d->rotor.speed > d->least) {
            d->aim = d->rotor.speed;
            d->charge = 0;
            go(d, RUN);
        } else if (doubtful(d, 0)) {
            go(d, OFF);
        } else if (foc_abs(d->rotor.speed) < d->least) {
            quiet(d);
            go(d, SHORT);
        }
        break;
    case SHORT:
        say(d, (foc_ab){0}, (foc_ab){0}, bus);
        d->duty[0] = d->duty[1] = d->duty[2] = 0;
        d->doubt = size2(d->amps) < STILL * STILL ? d->doubt + 1 : 0;
        if ((float)d->doubt > 2e-3f * c->hertz || longer(d, 0.5f))
            go(d, OFF);
        break;
    case REST:
        on = false;
        if (longer(d, 0.15f))
            go(d, OFF);
        break;
    default:
        on = false;
    }
    /* A state that has just given up takes the transistors along. */
    if (d->state == OFF || d->state == REST || d->state == FAILED)
        on = false;
    if (d->mute)
        on = on && --d->mute == 0;
    d->told_speed = d->state == RUN || d->state == BRAKE ? foc_abs(d->rotor.speed) : d->state == PUSH ? d->pace : 0;
    for (int i = 0; i < 3; i++)
        duty[i] = d->duty[i];
    return on;
}

#if defined(__clang__) && defined(__arm__)
#pragma clang section text = ""
#endif

void drive_init(drive *d, const drive_config *c) {
    *d = (drive){.c = *c, .share = 1, .ohms = c->ohms, .henries = c->henries};
    d->period = 1 / c->hertz;
    d->least = 0.5f * c->rpm_least * c->poles * (FOC_TAU / 60);
    d->tuning = foc_tune(d->ohms, d->henries, d->period, 0.5f);
}

void drive_wants(drive *d, float rpm) {
    if (rpm > 0) {
        d->wanted = foc_clamp(rpm, d->c.rpm_least, d->c.rpm_most) * d->c.poles * (FOC_TAU / 60);
    } else {
        d->wanted = 0;
        d->forgive = true;
    }
}

void drive_stop(drive *d) {
    d->wanted = 0;
}

float drive_rpm(const drive *d) {
    return d->told_speed * (60 / FOC_TAU) / d->c.poles;
}
