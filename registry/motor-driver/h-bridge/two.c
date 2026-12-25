/* Two full bridges in one case. The file of a part has its numbers and includes this one.
 *
 * Not in here: the turn-off when the chip is too hot (the check of the ratings tells of that), the
 * slopes of the outputs, the charge pump. */
typedef struct two {
    bridge b[2];
    bool powered, awake;
    nh_time wakes_at;
    ignored ignored;
} two;

static void rails(nh_part *p, bool on) {
#ifdef VINT_VOLTS
    nh_tune(p, VINT_VOLTS, on ? 3.3 : 0);
    nh_tune(p, VCP_VOLTS, on ? 5 : 0);
#endif
    nh_load(p, SUPPLY, on ? AWAKE : ASLEEP);
}

static const char *const WHY[] = {0, "it sleeps"};

static void go_on(nh_part *p, two *s) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (!s->powered)
        return;
    if (!nh_level(p, ENABLE)) {
        if (s->awake || s->wakes_at) {
            for (int i = 0; i < 2; i++)
                bridge_off(p, &KIND[i], &s->b[i]);
            rails(p, false);
        }
        s->awake = false;
        s->wakes_at = 0;
    } else if (!s->awake && !s->wakes_at) {
        s->wakes_at = now + WAKE;
        rails(p, true);
    } else if (!s->awake && now >= s->wakes_at) {
        s->awake = true;
    }
    uint8_t to[2][2];
    inputs(p, to);
    bool asks = drives_with(to[0][0], to[0][1]) || drives_with(to[1][0], to[1][1]);
    next = ignored_ask(p, &s->ignored, asks, !nh_level(p, ENABLE), WHY);
    if (s->awake) {
        for (int i = 0; i < 2; i++) {
            bridge_ask(p, &KIND[i], &s->b[i], to[i][0], to[i][1]);
            next = earlier(next, bridge_step(p, &KIND[i], &s->b[i]));
        }
    } else if (s->wakes_at) {
        next = s->wakes_at;
    }
#ifdef FAULT
    nh_drive(p, FAULT, s->b[0].shorted || s->b[1].shorted ? NH_LOW : NH_Z);
#endif
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    two *s = state;
    *s = (two){.powered = on};
    for (int i = 0; i < 2; i++)
        bridge_off(p, &KIND[i], &s->b[i]);
    if (!on)
        return;
    static const int DOWN[] = {PULLED_DOWN};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
    rails(p, false);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model two_model = {
    .name = "two-bridges", .state_size = sizeof(two), .power = power, .wake = wake, .edge = edge};
