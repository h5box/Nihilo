#include "drive.h"

/* What the drive does. Every try begins at LISTEN: whoever switches it on may have done so a moment ago, and then the
 * fan still turns. It never brakes: a motor that turns gives less voltage than the supply that drove it there, so with
 * all six off nothing flows back into cells that may not take it, and the air stops the fan. */
enum {
    OFF,    /* no transistor conducts */
    LISTEN, /* the lower ones do: a rotor that turns shows itself by a current */
    CATCH,  /* it does turn: two short looks tell where it is and how fast */
    FEEL,   /* inductance */
    ALIGN,  /* resistance; and the rotor comes to a place that is known */
    PUSH,   /* a current takes it along */
    RUN,
    REST, /* between two tries */
    FAILED,
};

/* A into a wire below which nothing turns */
#define STILL 1.0f
/* V for the look at the inductance: 6 A at 5 uH. What the winding holds then goes back into the supply in the next
 * period, and if the cells take nothing back it stays in the capacitors. 2 V, 12 A, lifted them to 13.6 V from 12.6
 * where they have a fifth less than they say. This brings a quarter of that, and the look is as good. */
#define FEEL_VOLTS 1.0f
/* Of the flux that is added up, so much is brought back to its known size in each period: 100 of them forget an error,
 * and a voltage that is 10 mV off turns the angle by 5 degrees at the lowest speed. */
#define PULL 0.01f
/* And so much more for each radian that the field turns in a period. Without it a winding that is a sixth colder than
 * when it was measured makes angle and current swing at 20000 turns, up to 39 A; with it one of half the resistance
 * does not. */
#define PULL_TURNS 0.15f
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
/* s without a pulse before a start: what a gate driver needs that has been asleep, and then whoever brings the readings
 * to learn anew what they are without a current */
#define WAKES_S 6e-3f

#if defined(__clang__) && defined(__arm__)
#pragma clang section text = ".ramcode"
#endif

/* Angle of a vector as a share of a turn, off by 1e-5 rad at the most: Hastings' polynomial for an eighth of a turn. */
static uint32_t direction(foc_ab x) {
    const float a = foc_abs(x.a), b = foc_abs(x.b), most = a > b ? a : b, least = a > b ? b : a;
    if (!(most > 0))
        return 0;
    const float r = least / most, s = r * r;
    float angle =
        r * (0.99997726f +
             s * (-0.33262347f + s * (0.19354346f + s * (-0.11643287f + s * (0.05265332f - s * 0.01172120f)))));
    angle = b > a ? FOC_TAU / 4 - angle : angle;
    angle = x.a < 0 ? FOC_TAU / 2 - angle : angle;
    return foc_turn(x.b < 0 ? -angle : angle);
}

FOC_INLINE float size2(foc_ab x) {
    return x.a * x.a + x.b * x.b;
}

FOC_INLINE foc_angle sum(foc_angle x, foc_angle y) {
    return (foc_angle){x.sin * y.cos + x.cos * y.sin, x.cos * y.cos - x.sin * y.sin};
}

/* Sine and cosine of up to 0.6 rad, off by 6e-6 at the most: how far the field turns in a period. */
FOC_INLINE foc_angle little(float x) {
    const float y = x * x;
    return (foc_angle){x * (1 - y * (1.0f / 6 - y * (1.0f / 120))),
                       1 - y * (0.5f - y * (1.0f / 24 - y * (1.0f / 720)))};
}

/* An angle to which small ones have been added is off its circle by what they were rounded. */
FOC_INLINE foc_angle evened(foc_angle x) {
    const float by = 1.5f - 0.5f * (x.sin * x.sin + x.cos * x.cos);
    return (foc_angle){x.sin * by, x.cos * by};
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
    d->turning = (foc_angle){0, 1};
    d->want = d->got = d->seen = (foc_dq){0};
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
static void say(drive *d, foc_ab volts, foc_ab amps) {
    const float per_volt = d->per_volt, dead = d->dead;
    const float a = volts.a * per_volt, b = volts.b * per_volt * 0.866025404f;
    const float v = b - 0.5f * a, w = -b - 0.5f * a;
    const float high = a > v ? (a > w ? a : w) : v > w ? v : w, low = a < v ? (a < w ? a : w) : v < w ? v : w;
    const float middle = 0.5f - 0.5f * (high + low), room = d->c.duty_most - dead - high;
    const float shift = middle < room ? middle : room;
    /* All of the dead time from the current up that a period of the supply brings about in the winding */
    /* With a rotor that stands still the three shares are nearly the same, and then the current hardly ripples: 1 A
     * keeps its sign. Half of the dead time forgotten there made the resistance that align() measures 15 % too small.
     */
    const float lost = d->state == ALIGN ? dead : d->lost * per_volt;
    const float ia = amps.a * lost, ib = amps.b * lost * 0.866025404f, half = 0.5f * ia;
    const float x = a + shift + foc_clamp(ia, -dead, dead);
    const float y = v + shift + foc_clamp(ib - half, -dead, dead);
    const float z = w + shift + foc_clamp(-ib - half, -dead, dead);
    d->duty[0] = x > 0 ? x : 0;
    d->duty[1] = y > 0 ? y : 0;
    d->duty[2] = z > 0 ? z : 0;
    d->volts[1] = d->volts[0];
    d->volts[0] = volts;
}

static void short_all(drive *d) {
    d->volts[1] = d->volts[0];
    d->volts[0] = (foc_ab){0};
    d->duty[0] = d->duty[1] = d->duty[2] = 0;
}

/* The current loop in a frame that stands at `x` when the currents are sampled and turns by `turning` in a period. The
 * voltage counts from half a period later on and for a whole one: its middle is a period behind the sample. */
static void press(drive *d, foc_angle x, foc_dq ahead) {
    d->seen = foc_park(d->amps, x);
    const foc_dq error = {d->want.d - d->seen.d, d->want.q - d->seen.q};
    foc_dq got = foc_loop_wants(&d->loop, &d->tuning, error, ahead);
    if (got.d * got.d + got.q * got.q > d->fits * d->fits)
        got = foc_limit(got, d->fits);
    d->got = got;
    foc_loop_got(&d->loop, &d->tuning, d->got, ahead, d->turning);
    say(d, foc_unpark(d->got, sum(x, d->turning)), d->amps);
}

/* ------------------------------------------------------------------- looking */

/* Where the lower transistor conducts for a short time only, the amplifier behind its shunt has not settled yet when
 * the current is sampled, and the third one, which is looked at after the others, may no longer flow there. All three
 * add up to nothing, and what is missing from that goes to those that are worth least. */
FOC_INLINE float doubted(float duty) {
    float x = duty * duty;
    x *= x;
    return 0.02f + x * x;
}
static foc_ab weighed(const drive *d, const float amps[3]) {
    const float u = doubted(d->duty[0]), v = doubted(d->duty[1]);
    const float w = d->duty[2] > d->third_most ? 1000 : doubted(d->duty[2]);
    const float left = (amps[0] + amps[1] + amps[2]) / (u + v + w);
    return foc_clarke(amps[0] - left * u, amps[1] - left * v, amps[2] - left * w);
}

/* From here on the magnets are taken to point to `at` and to turn. */
static void follow(drive *d, uint32_t at, float speed) {
    const float pole = foc_decay(-FOC_TAU * FOLLOW * d->period);
    d->follow = 1 - pole * pole;
    d->pull = (1 - pole) * (1 - pole) / d->period;
    d->speed = speed;
    d->moves = little(speed * d->period);
    d->x = foc_sincos(at);
    d->all = (foc_ab){d->c.flux * d->x.cos + d->henries * d->amps.a, d->c.flux * d->x.sin + d->henries * d->amps.b};
    d->induced = 1;
    d->doubt = 0;
}

/* While the transistors rest nothing can be seen: the magnets go on as they did. */
static void expect(drive *d) {
    d->x = evened(sum(d->x, d->moves));
    d->all = (foc_ab){d->c.flux * d->x.cos, d->c.flux * d->x.sin};
}

/* From one sample to the next the voltage was half that of the period before and half that of this one. */
static void observe(drive *d, foc_ab before) {
    const float half = 0.5f * d->period, l = d->henries, per_flux = d->per_flux;
    const foc_ab now = d->amps;
    const foc_ab rise = {half * (d->volts[0].a + d->volts[1].a - d->ohms * (now.a + before.a)),
                         half * (d->volts[0].b + d->volts[1].b - d->ohms * (now.b + before.b))};
    d->all.a += rise.a;
    d->all.b += rise.b;
    d->gained = (foc_ab){rise.a - l * (now.a - before.a), rise.b - l * (now.b - before.b)};
    /* Of the magnets, 1 long */
    const foc_ab magnets = {(d->all.a - l * now.a) * per_flux, (d->all.b - l * now.b) * per_flux};
    const float pull = PULL + PULL_TURNS * foc_abs(d->moves.sin);
    const float back = pull * d->c.flux * foc_clamp(1 - size2(magnets), -4, 1);
    d->all.a += back * magnets.a;
    d->all.b += back * magnets.b;

    const foc_angle x = sum(d->x, d->moves);
    float off = foc_clamp(magnets.b * x.cos - magnets.a * x.sin, -1, 1);
    if (magnets.a * x.cos + magnets.b * x.sin < 0)
        off = off < 0 ? -1 : 1;
    const float by = d->follow * off;
    d->speed += d->pull * off;
    d->x = evened((foc_angle){x.sin + by * x.cos, x.cos - by * x.sin});
}

/* The magnets that seem to turn should also induce what they would. The flux cannot tell: it is made to have the right
 * size, and a rotor that stands still while the sum of small errors turns looks like one that runs. Beside that, how
 * far they will have gone when they are looked at again. */
static void compare(drive *d) {
    const float step = d->speed * d->period, due = step * d->c.flux;
    const foc_angle middle = sum(d->x, little(-0.5f * step));
    const float across = d->gained.b * middle.cos - d->gained.a * middle.sin;
    const float share = foc_abs(step) > 0.01f ? foc_clamp(across / due, -3, 3) : 0;
    d->induced += (share - d->induced) * (400 * d->period);
    d->moves = little(step);
}

/* ------------------------------------------------------------------- running */

/* What the motor may have: as the cells, the copper and the heat allow. */
static float allowed(const drive *d, float speed) {
    const drive_config *c = &d->c;
    const float cool = foc_clamp(5 - 5 * d->warmth / (c->amps_most * c->amps_most), 0, 1);
    const float motor = (c->amps_long + (c->amps_most - c->amps_long) * cool) * d->share;
    const float spare = foc_clamp(10 * d->extra / ((c->supply_most - c->supply_long) * c->supply_s), 0, 1);
    const float full = foc_clamp((d->supply - c->volts_least) / (c->volts_full - c->volts_least), 0.2f, 1);
    const float pack = (c->supply_long + (c->supply_most - c->supply_long) * spare) * full;
    /* 3/2 of the voltage along the current, times the current, is what the cells give. */
    const float along = speed * c->flux + d->ohms * d->seen.q;
    const float cells = pack * d->supply / (1.5f * (along > 0.1f ? along : 0.1f));
    return motor < cells ? motor : cells;
}

/* The loop of the speed alone lets the wheel run 3 % too fast when all of the air is gone at once. Above the greatest
 * speed the current therefore ends within two parts in a thousand. When it ended between 1.002 and 1.006 the wheel got
 * past 27 000 turns with a clock that is 1.5 % too fast (test/control.c). */
#define OVER_GAIN 500.0f
#define OVER_ENDS (1.002f * OVER_GAIN)

/* The current for the next period. */
static void lead(drive *d) {
    const drive_config *c = &d->c;
    const float speed = d->speed, kt = 1.5f * c->flux * c->poles;
    const float wanted = d->wanted < d->most ? d->wanted : d->most;
    /* Faster along a ramp; slower as the air wants it. */
    const float rise = c->ramp * c->poles * d->period, ahead = speed + 0.1f * wanted;
    d->aim = d->aim + rise < wanted ? d->aim + rise : wanted;
    d->aim = d->aim > ahead ? ahead : d->aim;

    const float gain = LEAD * c->inertia / (kt * c->poles), error = d->aim - speed;
    /* What makes it faster is known beforehand, so that the integral has the air alone. */
    const float mass = d->aim < wanted ? c->ramp * c->inertia / kt : 0;
    const float most = allowed(d, speed) * foc_clamp(OVER_ENDS - OVER_GAIN * speed * d->per_most, 0, 1),
                wish = gain * error + d->charge + mass;
    const float q = foc_clamp(wish, 0, most);
    /* A current that does not come because the voltage ends must not be saved up. */
    const bool short_of = q - d->seen.q > 2 && d->got.q > 0 && error > 0;
    if (!((wish > most || short_of) && error > 0) && !(wish < 0 && error < 0))
        d->charge += gain * LEVEL * error * d->period;
    d->charge = foc_clamp(d->charge, 0, most);

    /* Where the voltage ends, a current against the magnets makes them seem weaker, and the rotor faster. */
    const bool ends = d->got.d * d->got.d + d->got.q * d->got.q > 0.94f * d->fits * d->fits && error > 0;
    d->weak = foc_clamp(d->weak + (ends ? WEAKEN : -WEAKEN) * d->period, 0, c->amps_weak);
    d->want = (foc_dq){-d->weak, q};
}

/* Nothing here brakes: lead() asks for no current against the turning. So a motor that gives current back is faster
 * than the bridge has voltage for. Left alone it gets slower then, by more than 1 % in 20 ms even with twice the
 * inertia and without any air. If it does not, something else turns it, and the bridge has become a brake: with cells
 * of 9.6 V a wind was held at 25 000 turns, below the speed that is an error, and 12 A went into the cells for as long
 * as it blew. */
#define SLOWS 0.99f
static bool driven(drive *d) {
    if (d->taken > -d->c.supply_back) {
        d->back = 0;
        return false;
    }
    if (!(d->back > 0))
        d->before = d->speed;
    d->back += d->period;
    if (d->back < d->c.fault_s)
        return false;
    d->back = 0;
    return d->speed > SLOWS * d->before;
}

static bool doubtful(drive *d, float least) {
    const bool bad = foc_abs(d->speed) < least || d->induced < 0.5f || d->induced > 1.7f;
    d->doubt = bad ? d->doubt + 1 : d->doubt > 0 ? d->doubt - 1 : 0;
    return (float)d->doubt > 5e-3f * d->c.hertz;
}

/* From the frame of the push into that of the magnets, without a jump of the voltage. */
static void hand_over(drive *d) {
    const foc_angle old = foc_sincos(d->at);
    d->loop.integral = foc_park(foc_unpark(d->loop.integral, old), d->x);
    d->loop.integral.q -= d->speed * d->c.flux;
    d->seen = foc_park(d->amps, d->x);
    d->aim = d->speed;
    d->charge = d->seen.q > 0 ? d->seen.q : 0;
    d->weak = 0;
    d->doubt = 0;
    d->steady = 0;
}

/* ------------------------------------------------------------------ starting */

/* All lower transistors conduct. A fan at full speed brings some 30 A in a period: they let go as soon as that is seen.
 */
static bool listen(drive *d) {
    const float amps2 = size2(d->amps), push = d->c.amps_push;
    short_all(d);
    if (amps2 > push * push) {
        go(d, CATCH);
        return false;
    }
    if (longer(d, 600e-6f) && amps2 < STILL * STILL)
        go(d, FEEL);
    else if (longer(d, 1))
        stumble(d, DRIVE_LOST);
    return true;
}

/* The lower transistors conduct for a period, and what flows then is what the magnets have induced meanwhile. The two
 * looks are 3 periods apart, at 30000 periods in a second half a turn of the field at 5000 of them. */
enum { FALLS = 20, APART = 3 };
static bool catch (drive *d) {
    const uint32_t k = d->since;
    short_all(d);
    if (k == FALLS + 1)
        d->felt = d->amps;
    if (k == FALLS + 1 + APART) {
        if (size2(d->amps) < STILL * STILL) {
            go(d, LISTEN);
            return false;
        }
        const uint32_t now = direction(d->amps);
        const float turns = (float)(int32_t)(now - direction(d->felt)) * (FOC_TAU / FOC_TURN);
        const float speed = turns * d->c.hertz / APART;
        /* The current is against what the magnets have induced, and that is a quarter of a turn ahead of where they
         * were in the middle of the look. The transistors were on from the callback of the period before, a third of a
         * period after its sample, to this sample. */
        const uint32_t at = now + 0x40000000u + foc_turn(0.35f * speed * d->period);
        /* One that the wind turns backwards slows down each time that the lower transistors conduct. */
        if (speed < d->least) {
            go(d, LISTEN);
            return false;
        }
        quiet(d);
        d->amps = (foc_ab){0};
        follow(d, at, speed);
        d->turning = d->moves;
        d->aim = speed;
        d->charge = d->weak = 0;
        d->steady = 0;
        d->mute = 3;
        d->felt_ohms = false;
        d->starts++;
        go(d, RUN);
        return false;
    }
    return k == FALLS || k == FALLS + APART;
}

/* A voltage for a period, and back: in the middle of both flows half of what the first one brings. Along each phase, so
 * that it does not matter where the magnets stand. */
static void feel(drive *d) {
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
        d->lost = d->dead * 8 * d->henries * d->c.hertz;
        d->tuning = foc_tune(d->ohms, d->henries, d->period, 0.5f);
        quiet(d);
        d->swing = 0;
        d->sum[0] = d->sum[1] = d->sum[2] = d->sum[3] = 0;
        go(d, ALIGN);
        return;
    }
    if (step == 1 || step == 2)
        d->sum[0] += d->amps.a * x.cos + d->amps.b * x.sin;
    say(d, step == 0 ? one : step == 1 ? (foc_ab){-one.a, -one.b} : (foc_ab){0}, step < 2 ? flows : (foc_ab){0});
}

/* A rotor that is held by a current swings around it like a pendulum, and nothing but its bearings would stop it. What
 * the magnets induce across the current tells how fast it swings: a current against that takes the energy out. `ahead`
 * is how fast it should turn. */
static foc_dq calmed(drive *d, float amps, float ahead) {
    const float across = d->got.q - d->ohms * d->seen.q - ahead * d->c.flux;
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
static void align(drive *d) {
    const float push = d->c.amps_push;
    d->at = longer(d, SIDE_S) ? 0 : 0xc0000000u;
    d->want = calmed(d, longer(d, WHOLE_S) ? 0.5f * push : push, 0);
    if (longer(d, HALF_S)) {
        const float ohms = (d->sum[0] - d->sum[2]) / (d->sum[1] - d->sum[3]);
        d->felt_ohms = ohms > 0.4f * d->c.ohms && ohms < 2.5f * d->c.ohms;
        if (d->felt_ohms)
            d->ohms = ohms;
        d->tuning = foc_tune(d->ohms, d->henries, d->period, 0.5f);
        d->starts++;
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
static void push(drive *d) {
    const float speed = d->speed;
    const bool alike = foc_abs(speed - d->pace) < 0.3f * d->pace && d->induced > 0.6f && d->induced < 1.5f;
    d->doubt = alike ? d->doubt + 1 : 0;
    if (d->pace >= d->least && (float)d->doubt > 3e-3f * d->c.hertz) {
        hand_over(d);
        go(d, RUN);
        lead(d);
        return;
    }
    if (longer(d, PUSH_S + 0.05f)) {
        stumble(d, DRIVE_BLOCKED);
        return;
    }
    d->pace = foc_clamp(d->pace + d->least * d->period / PUSH_S, 0, d->least);
    d->at += foc_turn(d->pace * d->period);
    d->turning = little(d->pace * d->period);
    d->want = calmed(d, d->c.amps_push, d->pace);
}

/* -------------------------------------------------------------- every period */

bool drive_step(drive *d, const drive_sample *now, float duty[3]) {
    const float bus = now->volts > 1 ? now->volts : 1;
    const foc_ab before = d->amps;
    d->amps = weighed(d, now->amps);
    /* What flows into the motor comes back out of it. Where the bridge rests, or the third current was seen too late,
     * the sum says nothing, neither good nor bad. At full voltage that is a third of the time, some periods at a time,
     * and the next sum counts for them as well: a broken transistor must not get more time there. */
    if (d->on) {
        d->due += d->creeps;
        if (d->duty[2] <= d->third_most) {
            d->astray += (now->amps[0] + now->amps[1] + now->amps[2] - d->astray) * d->due;
            d->due = 0;
        }
    }
    d->bus = bus;
    d->per_volt = 1 / bus;
    if (!(d->supply > 0))
        d->supply = bus;
    /* With the pack switched off the capacitors alone hold the supply, and a control that asks them for so many watts
     * pumps them up and down, higher each time: at 30 000 turns past 25 V within a millisecond. */
    d->gone = d->on && foc_abs(bus - d->supply) > d->c.volts_jump;
    /* What fits between the wires, less the dead time */
    d->fits = d->share_most * bus;
    d->since++;

    if (d->mute)
        expect(d);
    else if (d->state == PUSH || d->state == RUN)
        observe(d, before);
    bool on = true;
    switch (d->state) {
    case RUN:
        press(d, d->x, (foc_dq){0, d->speed * d->c.flux});
        break;
    case ALIGN:
    case PUSH:
        press(d, foc_sincos(d->at), (foc_dq){0});
        break;
    case LISTEN:
        on = listen(d);
        break;
    case CATCH:
        on = catch (d);
        break;
    case FEEL:
        feel(d);
        break;
    default:
        on = false;
    }
    if (d->mute)
        on = on && --d->mute == 0;
    on = on && !d->gone;
    duty[0] = d->duty[0];
    duty[1] = d->duty[1];
    duty[2] = d->duty[2];
    d->on = on;
    return on;
}

/* What flows out of the pack, and for how long it may. */
static void account(drive *d) {
    const drive_config *c = &d->c;
    /* What the motor got in this period; its voltage was said in the one before. */
    const float amps = d->on ? 1.5f * (d->volts[1].a * d->amps.a + d->volts[1].b * d->amps.b) * d->per_volt : 0;
    d->taken += (amps - d->taken) * (100 * d->period);
    d->supply += (d->bus - d->supply) * (500 * d->period);

    const float spare = (c->supply_most - c->supply_long) * c->supply_s;
    d->extra = foc_clamp(d->extra + (c->supply_long - d->taken) * d->period, 0, spare);
    const float square = d->on ? size2(d->amps) : 0, heat = square - c->amps_long * c->amps_long;
    d->told_square += (square - d->told_square) * (50 * d->period);
    d->warmth = foc_clamp(d->warmth + heat * d->period, 0, c->amps_most * c->amps_most);
    const bool low = d->supply + c->pack_ohms * d->taken < c->volts_least;
    d->empty = low ? d->empty + d->period : 0;
    d->told_amps = d->taken;
    d->told_volts = d->supply;
}

/* Takes the transistors along when a state gives up. */
static bool idle(const drive *d) {
    return d->state == OFF || d->state == REST || d->state == FAILED;
}

bool drive_think(drive *d) {
    const drive_config *c = &d->c;
    const bool wanted = d->wanted > 0, was_on = !idle(d);
    account(d);
    if (d->forgive) {
        d->forgive = false;
        d->stumbles = 0;
        d->empty = 0;
        d->astray = d->due = 0;
        d->error = DRIVE_GOOD;
        if (d->state == FAILED)
            go(d, OFF);
    }
    if (d->state != FAILED && (wanted || was_on)) {
        /* Of the longest vector no phase has more than its length. */
        if (was_on && (d->tripped || size2(d->amps) > c->amps_trip * c->amps_trip))
            fail(d, DRIVE_AMPS);
        else if (foc_abs(d->astray) > c->amps_astray)
            fail(d, DRIVE_ASTRAY);
        else if (d->refused)
            fail(d, d->refused);
        else if (d->empty > 0.1f || d->bus > c->volts_trip)
            fail(d, DRIVE_VOLTS);
    }
    d->tripped = false;
    if (!wanted && !idle(d))
        go(d, OFF);
    else if (d->gone && !idle(d))
        stumble(d, DRIVE_VOLTS);

    if ((d->state == PUSH || d->state == RUN) && !d->mute)
        compare(d);
    switch (d->state) {
    case OFF:
        if (wanted && longer(d, WAKES_S)) {
            quiet(d);
            d->sum[0] = 0;
            go(d, LISTEN);
        }
        break;
    case ALIGN:
        align(d);
        break;
    case PUSH:
        push(d);
        break;
    case RUN:
        d->turning = d->moves;
        lead(d);
        d->fast = foc_abs(d->speed) > d->fault ? d->fast + d->period : 0;
        if (doubtful(d, 0.5f * d->least)) {
            stumble(d, foc_abs(d->speed) < d->least ? DRIVE_BLOCKED : DRIVE_LOST);
        } else if (d->fast > c->fault_s || driven(d)) {
            fail(d, DRIVE_FAST);
        } else if ((float)++d->steady > c->hertz) {
            d->stumbles = 0;
        }
        break;
    case REST:
        if (longer(d, 0.15f))
            go(d, OFF);
        break;
    default:
        break;
    }
    d->told_speed = d->state == RUN ? d->speed : d->state == PUSH ? d->pace : 0;
    d->on = d->on && !idle(d);
    return d->on;
}

void drive_trip(drive *d) {
    d->tripped = true;
}

void drive_let_go(drive *d) {
    d->mute = 0;
    if (d->state != FAILED)
        go(d, OFF);
}

#if defined(__clang__) && defined(__arm__)
#pragma clang section text = ""
#endif

void drive_init(drive *d, const drive_config *c) {
    *d = (drive){.c = *c, .share = 1, .ohms = c->ohms, .henries = c->henries};
    d->period = 1 / c->hertz;
    d->per_flux = 1 / c->flux;
    d->creeps = d->period / c->astray_s;
    d->dead = c->dead_s * c->hertz;
    d->third_most = 1 - 2 * c->third_s * c->hertz;
    d->share_most = (c->duty_most - 2 * d->dead) * 0.577350269f;
    d->lost = d->dead * 8 * d->henries * c->hertz;
    d->least = 0.5f * c->rpm_least * c->poles * (FOC_TAU / 60);
    d->per_most = 60 / FOC_TAU / (c->rpm_most * c->poles);
    drive_no_faster(d, c->rpm_most);
    d->fault = c->rpm_fault * c->poles * (FOC_TAU / 60);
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

void drive_no_faster(drive *d, float rpm) {
    d->most = rpm * d->c.poles * (FOC_TAU / 60);
}

void drive_stop(drive *d) {
    d->wanted = 0;
}

float drive_rpm(const drive *d) {
    return d->told_speed * (60 / FOC_TAU) / d->c.poles;
}
