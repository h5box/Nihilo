/* driver.c - plays the scheduler for tests of circuit.c.
 *
 * Reads a script, one command per line: a time in picoseconds, or `on <part>` or
 * `off <part>` for what a part does as soon as its supply comes or goes, and what
 * is to be done. Prints what the circuit answers and every event.
 *
 *   drive <pin> <z|l|h>            load <pin> <amps>
 *   pull <pin> <z|l|h>             ambient <celsius> <end>
 *   param <n> <value> <end> <tuned 0|1>   lean <n> <by>
 *   inject <net> none | source <volts> <ohms> | sine <volts> <amplitude> <hertz>
 *          <ohms> | discharge <volts> <farads> <ohms>
 *   turn <param> <angle> <speed> | torque <param> | charge <param>
 *   volts <net> .. | level <pin> | temperature | coulombs <part> | count <net>
 *   open <slot> <net> | close <slot> | trace <net> <0|1> | reset | stats | end
 *   look: asks for the next moment, as somebody does who comes in between
 *   memory: the most the program has held so far, in the unit of its system
 *
 * Arguments: the fidelity, `fast` or `exact`, then any of
 *   slice=<seed>  advances in pieces of random length
 *   move=<seed>   goes on at another address now and then, the old block erased
 *   ask=<seed>    asks questions now and then that nobody wants to know
 *   soil=<seed>   leaves bytes of chance where the next call has its variables
 *   time          tells how many seconds it takes, rounds of the loop, events,
 *                 calls of a solver and work
 */
#define _POSIX_C_SOURCE 200809L
#include "circuit_tables.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <time.h>

extern const double driver_params[];
extern const int driver_param_count, driver_nets, driver_pins, driver_parts;
extern const double driver_ambient;

typedef struct command {
    nh_time at;
    char *text;
    /* Most commands drive a pin. They are taken apart before time is measured. */
    int driven; /* or -1 */
    nh_out out;
} command;

typedef struct reaction {
    int part;
    bool on;
    char *text;
} reaction;

static command *commands;
static reaction *reactions;
static size_t command_count, reaction_count;
static nh_circuit *circuit;
static bool talks = true;

static uint64_t draw_random(uint64_t *seed) {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    return *seed;
}

void nh_trace(nh_circuit *c, int net, nh_time t, double volts) {
    (void)c;
    if (talks)
        printf("trace %d %llu %.17g\n", net, (unsigned long long)t, volts);
}

static nh_out level_of(const char *word) {
    return word[0] == 'h' ? NH_HIGH : word[0] == 'l' ? NH_LOW : NH_Z;
}

static void print_stats(nh_time t) {
    nh_net_stats *nets = calloc((size_t)driver_nets, sizeof *nets);
    nh_pin_stats *pins = calloc((size_t)driver_pins, sizeof *pins);
    nh_part_stats *parts = calloc((size_t)driver_parts, sizeof *parts);
    nh_supply_stats supply;
    nh_circuit_stats(circuit, t, nets, pins, parts, &supply);
    for (int i = 0; i < driver_nets; i++) {
        const nh_net_stats *n = &nets[i];
        printf("net %d %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g\n", i,
               n->min, n->max, n->volt_seconds, n->last, n->settled_at, n->settled_min, n->settled_max, n->lowest_high,
               n->highest_low, n->rise, n->fall, n->rises, n->falls, n->swings);
    }
    for (int i = 0; i < driver_pins; i++) {
        const nh_pin_stats *p = &pins[i];
        printf("pin %d %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g\n", i, p->min, p->max, p->over_supply,
               p->drive_amps, p->clamp_amps, p->clamp_sustained_amps, p->clamp_coulombs, p->doubtful);
    }
    for (int i = 0; i < driver_parts; i++)
        printf("part %d %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g %.12g\n", i, parts[i].coulombs,
               parts[i].peak_amps, parts[i].peak_volts, parts[i].joules, parts[i].peak_watts, parts[i].together,
               parts[i].together_with, parts[i].together_seconds, parts[i].together_amps, parts[i].together_joules);
    printf("supply %.12g %.12g %.12g %.12g\n", supply.coulombs, supply.peak_amps, supply.joules,
           1e-12 * (double)supply.peak_at);
    free(nets);
    free(pins);
    free(parts);
}

static void inject(nh_time t, char *args) {
    char kind[16] = "";
    int net = 0, used = 0;
    nh_injection what = {.kind = NH_INJ_NONE};
    sscanf(args, "%d %15s%n", &net, kind, &used);
    args += used;
    if (!strcmp(kind, "source")) {
        what.kind = NH_INJ_SOURCE;
        sscanf(args, "%lf %lf", &what.volts, &what.ohms);
    } else if (!strcmp(kind, "sine")) {
        what.kind = NH_INJ_SINE;
        sscanf(args, "%lf %lf %lf %lf", &what.volts, &what.amplitude, &what.hertz, &what.ohms);
    } else if (!strcmp(kind, "discharge")) {
        what.kind = NH_INJ_DISCHARGE;
        sscanf(args, "%lf %lf %lf", &what.volts, &what.farads, &what.ohms);
    }
    nh_circuit_inject(circuit, t, net, &what);
}

/* False for `end`. */
static bool execute(nh_time t, char *text) {
    char verb[16] = "", word[16] = "";
    int used = 0, index = 0, other = 0;
    double x = 0, y = 0;
    unsigned long long end = 0;
    sscanf(text, "%15s%n", verb, &used);
    char *args = text + used;
    if (!strcmp(verb, "drive") && sscanf(args, "%d %15s", &index, word) == 2) {
        nh_circuit_drive(circuit, t, index, level_of(word));
    } else if (!strcmp(verb, "pull") && sscanf(args, "%d %15s", &index, word) == 2) {
        nh_circuit_pull(circuit, t, index, level_of(word));
    } else if (!strcmp(verb, "load") && sscanf(args, "%d %lf", &index, &x) == 2) {
        nh_circuit_load(circuit, t, index, x);
    } else if (!strcmp(verb, "param") && sscanf(args, "%d %lf %llu %d", &index, &x, &end, &other) == 4) {
        nh_circuit_param(circuit, t, index, x, end, other);
    } else if (!strcmp(verb, "lean") && sscanf(args, "%d %lf", &index, &x) == 2) {
        nh_circuit_lean(circuit, t, index, x);
    } else if (!strcmp(verb, "ahead") && sscanf(args, "%llu %d %lf", &end, &index, &x) == 3) {
        nh_circuit_param(circuit, t + end, index, x, t + end, 0);
    } else if (!strcmp(verb, "ambient") && sscanf(args, "%lf %llu", &x, &end) == 2) {
        nh_circuit_ambient(circuit, t, x, end);
    } else if (!strcmp(verb, "turn") && sscanf(args, "%d %lf %lf", &index, &x, &y) == 3) {
        nh_circuit_turn(circuit, t, index, x, y, 0);
    } else if (!strcmp(verb, "half")) {
        /* Both sides are driven in the same way. */
        nh_half h = {0};
        double volts = 0, up = 0, down = 0, ohms = 0;
        sscanf(args, "%d %d %lf %lf %lf %lf %lf %lf %lf", &index, &other, &h.hertz, &h.on[0], &h.on[1], &volts, &up,
               &down, &ohms);
        for (int i = 0; i < 2; i++) {
            h.volts[i] = volts;
            h.up_amps[i] = up;
            h.down_amps[i] = down;
            h.up_ohms[i] = h.down_ohms[i] = ohms;
        }
        printf("half %llu %d %d\n", (unsigned long long)t, index, nh_circuit_half(circuit, t, index, other, &h));
    } else if (!strcmp(verb, "now") && sscanf(args, "%d", &index) == 1) {
        nh_half_now n;
        bool even = nh_circuit_half_now(circuit, t, index, &n);
        printf("now %llu %d %d %.12g %.12g %.12g %.12g %.12g %.12g\n", (unsigned long long)t, index, even, n.amps,
               n.drop[0], n.drop[1], n.source, n.coulombs[0], n.coulombs[1]);
    } else if (!strcmp(verb, "torque") && sscanf(args, "%d", &index) == 1) {
        printf("torque %llu %d %.12g\n", (unsigned long long)t, index, nh_circuit_torque(circuit, t, index));
    } else if (!strcmp(verb, "amps") && sscanf(args, "%d", &index) == 1) {
        printf("amps %llu %d %.12g\n", (unsigned long long)t, index, nh_circuit_amps(circuit, t, index));
    } else if (!strcmp(verb, "charge") && sscanf(args, "%d", &index) == 1) {
        printf("charge %llu %d %.12g\n", (unsigned long long)t, index, nh_circuit_charge(circuit, t, index));
    } else if (!strcmp(verb, "inject")) {
        inject(t, args);
    } else if (!strcmp(verb, "volts")) {
        printf("volts %llu", (unsigned long long)t);
        for (; sscanf(args, "%d%n", &index, &used) == 1; args += used)
            printf(" %.12g", nh_circuit_volts(circuit, t, index));
        printf("\n");
    } else if (!strcmp(verb, "level") && sscanf(args, "%d", &index) == 1) {
        printf("level %llu %d %d\n", (unsigned long long)t, index, nh_circuit_level(circuit, index));
    } else if (!strcmp(verb, "eye") && sscanf(args, "%d %lf", &index, &x) == 2) {
        printf("eye %llu %d %d\n", (unsigned long long)t, index, nh_circuit_eye(circuit, t, index, x));
    } else if (!strcmp(verb, "strains")) {
        nh_strain *s = calloc((size_t)nh_circuit_strained() + 1, sizeof *s);
        nh_circuit_strains(circuit, t, s);
        for (int i = 0; i < nh_circuit_strained(); i++)
            for (int w = 0; w < NH_WIDTHS; w++)
                printf("strain %llu %d %d %.12g %.12g %.12g\n", (unsigned long long)t, s[i].part, w,
                       s[i].worst[w].joules, s[i].worst[w].volts, (double)s[i].worst[w].from * 1e-12);
        free(s);
    } else if (!strcmp(verb, "memory")) {
        struct rusage u;
        getrusage(RUSAGE_SELF, &u);
        printf("memory %llu 0 %ld\n", (unsigned long long)t, u.ru_maxrss);
    } else if (!strcmp(verb, "temperature")) {
        printf("temperature %llu %.12g\n", (unsigned long long)t, nh_circuit_ambient_now(circuit, t));
    } else if (!strcmp(verb, "coulombs") && sscanf(args, "%d", &index) == 1) {
        printf("coulombs %llu %d %.12g\n", (unsigned long long)t, index, nh_circuit_coulombs(circuit, t, index));
    } else if (!strcmp(verb, "count") && sscanf(args, "%d", &index) == 1) {
        nh_circuit_count(circuit, index, &x, &y);
        printf("count %llu %d %.12g %.12g\n", (unsigned long long)t, index, x, y);
    } else if (!strcmp(verb, "open") && sscanf(args, "%d %d", &index, &other) == 2) {
        nh_circuit_open(circuit, t, index, other);
    } else if (!strcmp(verb, "close") && sscanf(args, "%d", &index) == 1) {
        nh_circuit_close(circuit, t, index, &x, &y);
        printf("window %llu %d %.12g %.12g\n", (unsigned long long)t, index, x, y);
    } else if (!strcmp(verb, "trace") && sscanf(args, "%d %d", &index, &other) == 2) {
        nh_circuit_trace(circuit, t, index, other);
    } else if (!strcmp(verb, "look")) {
        nh_circuit_next(circuit);
    } else if (!strcmp(verb, "reset")) {
        nh_circuit_reset_stats(circuit, t);
    } else if (!strcmp(verb, "stats")) {
        printf("stats %llu\n", (unsigned long long)t);
        print_stats(t);
    } else if (!strcmp(verb, "end")) {
        return false;
    } else {
        fprintf(stderr, "what is `%s`?\n", text);
        exit(2);
    }
    return true;
}

static void react(const nh_event *e, nh_time t) {
    if (e->kind != NH_EV_POWER)
        return;
    for (size_t i = 0; i < reaction_count; i++)
        if (reactions[i].part == e->index && reactions[i].on == e->high)
            execute(t, reactions[i].text);
}

static bool obey(const command *q) {
    if (q->driven < 0)
        return execute(q->at, q->text);
    nh_circuit_drive(circuit, q->at, q->driven, q->out);
    return true;
}

static int by_time(const void *a, const void *b) {
    const command *x = a, *y = b;
    if (x->at != y->at)
        return x->at < y->at ? -1 : 1;
    return x->text < y->text ? -1 : x->text > y->text;
}

static char *read_all(FILE *f) {
    size_t size = 0, room = 1 << 16;
    char *text = malloc(room);
    for (size_t n; (n = fread(text + size, 1, room - size - 1, f)) > 0;) {
        size += n;
        if (size + 1 == room)
            text = realloc(text, room *= 2);
    }
    text[size] = 0;
    return text;
}

static void read_script(char *text) {
    size_t lines = 1;
    for (char *p = text; *p; p++)
        lines += *p == '\n';
    commands = calloc(lines, sizeof *commands);
    reactions = calloc(lines, sizeof *reactions);
    for (char *line = strtok(text, "\n"); line; line = strtok(0, "\n")) {
        int part, used = 0;
        if (sscanf(line, "on %d %n", &part, &used) == 1 && used)
            reactions[reaction_count++] = (reaction){part, true, line + used};
        else if (sscanf(line, "off %d %n", &part, &used) == 1 && used)
            reactions[reaction_count++] = (reaction){part, false, line + used};
        else {
            char *rest;
            command *q = &commands[command_count++];
            q->at = strtoull(line, &rest, 10);
            q->text = rest;
            char level[16];
            if (sscanf(rest, " drive %d %15s", &q->driven, level) == 2)
                q->out = level_of(level);
            else
                q->driven = -1;
        }
    }
    qsort(commands, command_count, sizeof *commands, by_time);
}

static uint64_t fingerprint(void) {
    const unsigned char *p = (const unsigned char *)circuit;
    uint64_t h = 1469598103934665603u;
    for (size_t i = 0; i < nh_circuit_size(); i++)
        h = (h ^ p[i]) * 1099511628211u;
    return h;
}

static void move(void) {
    size_t size = nh_circuit_size();
    nh_circuit *other = malloc(size + 4096);
    memcpy(other, circuit, size);
    memset(circuit, 0xa5, size);
    free(circuit);
    circuit = other;
}

static void soil(uint64_t *seed) {
    volatile uint64_t stack[2048];
    uint64_t dirt = draw_random(seed);
    for (size_t i = 0; i < sizeof stack / sizeof *stack; i++)
        stack[i] = dirt;
}

static int any(uint64_t *seed, int count) {
    return count ? (int)(draw_random(seed) % (uint64_t)count) : 0;
}

static void ask(uint64_t *seed, nh_time t) {
    nh_circuit_volts(circuit, t, any(seed, driver_nets));
    nh_circuit_level(circuit, any(seed, driver_pins));
    if (draw_random(seed) % 4)
        return;
    nh_supply_stats supply;
    nh_circuit_stats(circuit, t, 0, 0, 0, &supply);
    nh_circuit_coulombs(circuit, t, any(seed, driver_parts));
}

int main(int argc, char **argv) {
    /* Seconds. No run takes that long, unless it hangs. */
    setrlimit(RLIMIT_CPU, &(struct rlimit){10, 20});
    uint64_t slice = 0, moves = 0, asks = 0, soils = 0;
    nh_fidelity fidelity = NH_EXACT;
    bool timed = false;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "fast"))
            fidelity = NH_FAST;
        timed |= !strcmp(argv[i], "time");
        sscanf(argv[i], "slice=%lu", &slice);
        sscanf(argv[i], "move=%lu", &moves);
        sscanf(argv[i], "ask=%lu", &asks);
        sscanf(argv[i], "soil=%lu", &soils);
    }
    read_script(read_all(stdin));
    circuit = malloc(nh_circuit_size());
    memset(circuit, 0x5a, nh_circuit_size());
    struct timespec from, to;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID, &from);
    nh_circuit_start(circuit, fidelity, driver_params, driver_ambient);
    nh_time now = 0;
    uint64_t rounds = 0, events = 0;
    for (size_t i = 0;; rounds++) {
        if (soils)
            soil(&soils);
        nh_time next = nh_circuit_next(circuit);
        if (nh_circuit_error(circuit)) {
            printf("error %s\n", nh_circuit_error(circuit));
            break;
        }
        if (next < now) {
            printf("error at %llu the circuit asks for a moment that is over: %llu\n", (unsigned long long)now,
                   (unsigned long long)next);
            break;
        }
        nh_time t = i < command_count && commands[i].at < next ? commands[i].at : next;
        if (t == NH_NEVER)
            break;
        while (slice && t > now + 1 && draw_random(&slice) % 3) {
            now += 1 + draw_random(&slice) % (t - now);
            if (now >= t)
                now = t - 1;
            nh_circuit_advance(circuit, now);
            if (nh_circuit_next(circuit) < t)
                printf("error the next event moved from %llu to %llu\n", (unsigned long long)t,
                       (unsigned long long)nh_circuit_next(circuit));
        }
        if (asks && draw_random(&asks) % 4 == 0)
            ask(&asks, now);
        if (moves && draw_random(&moves) % 8 == 0)
            move();
        now = t;
        nh_circuit_advance(circuit, t);
        nh_event e;
        while (nh_circuit_event(circuit, &e)) {
            events++;
            if (e.kind == NH_EV_MOVED)
                printf("moved %llu %d 1\n", (unsigned long long)t, e.index);
            else if (!timed)
                printf("event %llu %s %d %d\n", (unsigned long long)t, e.kind == NH_EV_POWER ? "power" : "edge",
                       e.index, e.high);
            react(&e, t);
        }
        if (asks && draw_random(&asks) % 4 == 0)
            ask(&asks, now);
        bool more = true;
        while (more && i < command_count && commands[i].at == t)
            more = obey(&commands[i++]);
        if (!more)
            break;
    }
    clock_gettime(CLOCK_THREAD_CPUTIME_ID, &to);
    printf("bytes %016llx\n", (unsigned long long)fingerprint());
    if (timed)
        printf("time %.9g %llu %llu %llu %llu\n",
               (double)(to.tv_sec - from.tv_sec) + (double)(to.tv_nsec - from.tv_nsec) * 1e-9,
               (unsigned long long)rounds, (unsigned long long)events, (unsigned long long)nh_circuit_solves(circuit),
               (unsigned long long)nh_circuit_work(circuit));
    return 0;
}
