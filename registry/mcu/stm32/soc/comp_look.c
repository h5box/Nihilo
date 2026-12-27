/* comp_look.c - when a comparator sees two voltages meet, for the chips that have some.
 *
 * The model looks at the voltages, for nothing calls it when two of them meet. A difference that shrinks is
 * looked at again half-way to where its last slope leads, so a crossing is found within some 10 ns; one
 * that rests, every microsecond, so a jump is seen up to that much late.
 *
 * The file of the chip says before it what a comparator is made of: comp_has[], with the block and the line of EXTI,
 * comp_out(), what it tells the rest of the chip, comp_delay() until its output follows, and COMP_CITE. After it comes
 * comp_above(), how far the plus input is above the point where the output changes. */

enum { COMP_LOOKS = 1000 * NH_NS, COMP_NEAR = 10 * NH_NS };

static double comp_above(nh_part *p, chip *c, int i);

static void comp_tells(nh_part *p, chip *c) {
    for (int i = 0; i < COMPARATORS; i++) {
        bool out = comp_out(c, i);
        if (out == c->comp[i].told)
            continue;
        c->comp[i].told = out;
        pad_out(p, c, comp_has[i].block, SIG_OUT);
        exti_edge(p, c, comp_has[i].line, out);
        timers_hear_comp(p, c, i);
    }
}

static double comp_pad(nh_part *p, chip *c, int i, int pad) {
    if (!bonded(c, pad)) {
        nh_fault(p, COMP_NAME "%d has " PAD_FORMAT " as an input, which this package does not bring out", i + 1,
                 PAD_NAME(pad));
        return 0;
    }
    if (pad_mode(c, pad) != MODE_ANALOG)
        nh_fault(p, COMP_NAME "%d has " PAD_FORMAT " as an input, which is not in analog mode (" COMP_CITE ")", i + 1,
                 PAD_NAME(pad));
    return nh_volts(p, c->pin_of[pad]);
}

/* Looks at all that are on and says when to look again. */
static void comp_look(nh_part *p, chip *c) {
    nh_time next = NEVER;
    for (int i = 0; i < COMPARATORS; i++) {
        comparator *own = &c->comp[i];
        if (!(own->csr & COMP_EN))
            continue;
        if (c->now < own->ready) {
            next = own->ready < next ? own->ready : next;
            continue;
        }
        double above = comp_above(p, c, i), moved = above - own->above;
        nh_time later = COMP_LOOKS;
        if (above > 0 != own->wants && above != 0) {
            own->wants = !own->wants;
            own->follows = own->wants == own->high ? NEVER : c->now + comp_delay(c, i);
            above = comp_above(p, c, i);
        } else if (moved * above < 0 && c->now > own->looked) {
            double half = (double)(c->now - own->looked) * above / -moved / 2;
            later = half < COMP_NEAR ? COMP_NEAR : half < COMP_LOOKS ? (nh_time)half : COMP_LOOKS;
        }
        if (c->now > own->looked) {
            own->above = above;
            own->looked = c->now;
        }
        if (own->follows <= c->now) {
            own->high = own->wants;
            own->follows = NEVER;
        }
        later += c->now;
        later = own->follows < later ? own->follows : later;
        next = later < next ? later : next;
    }
    wait_time(c, WAIT_COMP, next);
    comp_tells(p, c);
}

static void comp_due(nh_part *p, chip *c, int n) {
    (void)n;
    comp_look(p, c);
}

/* A converter to analog has another value. */
static void comp_moved(nh_part *p, chip *c) {
    for (int i = 0; i < COMPARATORS; i++)
        if (c->comp[i].csr & COMP_EN) {
            comp_look(p, c);
            return;
        }
}
