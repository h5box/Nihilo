/* Both forms of the solvers of one circuit, with numbers of chance for everything they are given. */
#include "circuit_tables.h"
#include <stdio.h>
#include <string.h>

extern const nh_circuit_def lists, plain;

enum { MOST = 20000, TRIES = 50 };
static double past[MOST], siemens[MOST], amps[MOST], leads[MOST], ties[MOST], card[MOST], inner[MOST], took[MOST],
    start[MOST];
typedef struct {
    int rounds;
    double y[MOST], inner[MOST], took[MOST], meters[MOST], at_once[MOST], after[MOST], mutual[MOST];
} answer;
static answer a, b;
static unsigned long long state = 1;

/* From 0.5 to 1.5. */
static double chance(void) {
    state = state * 6364136223846793005ull + 1442695040888963407ull;
    return 0.5 + (double)(state >> 32) / 4294967296.0;
}
static void fill(double *to, double times) {
    for (int i = 0; i < MOST; i++)
        to[i] = times * chance();
}
/* Pins lead from their nets to their supplies, and from no other node. */
static void fill_leads(int k) {
    const nh_cluster_def *c = &plain.cluster[k];
    memset(leads, 0, sizeof leads);
    for (int j = c->pins; j < c->pins + c->pin_count; j++) {
        const nh_pin_def *p = &plain.pin[plain.cluster_pins[j]];
        const int to[] = {p->low, p->high};
        for (int i = 0; i < 2; i++) {
            int rail = to[i] - c->at - c->nodes - c->coils;
            if (rail >= 0 && rail < c->rails)
                leads[(p->at - c->at) * c->rails + rail] = 0.1 * chance();
        }
    }
}
static void run(const nh_circuit_def *d, int k, answer *to) {
    memset(to, 0, sizeof *to);
    memcpy(to->y, start, sizeof start);
    nh_step s = {
        .rate = 1.5, .back = 0.5, .per_span = 1, .past = past, .siemens = siemens, .amps = amps, .leads = leads};
    s.ties = (const nh_line *)ties;
    s.card = card;
    s.inner = inner;
    s.took = took;
    s.y = to->y;
    s.inner_next = to->inner;
    s.took_next = to->took;
    s.meters = to->meters;
    s.at_once = to->at_once;
    s.after = to->after;
    s.mutual = to->mutual;
    to->rounds = d->cluster[k].solve(&s);
}

int main(void) {
    int solved = 0, all = 0;
    for (int k = 0; k < plain.clusters; k++) {
        const nh_cluster_def *c = &plain.cluster[k];
        if (!c->solve || !c->rails)
            continue;
        for (int i = 0; i < TRIES; i++) {
            fill(past, 1), fill(amps, 1), fill(ties, 0.1), fill(card, 0.1);
            fill_leads(k);
            fill(inner, 1), fill(took, 0.1), fill(start, 1), fill(siemens, 100);
            run(&lists, k, &a);
            run(&plain, k, &b);
            if (memcmp(&a, &b, sizeof a)) {
                printf("cluster %d with %d nodes and %d supplies differs in try %d\n", k, c->nodes, c->rails, i);
                return 1;
            }
            solved += b.rounds > 0 && b.after[0] == b.after[0] && b.after[0] != 0;
            all++;
        }
    }
    printf("%d of %d have a solution\n", solved, all);
    return solved * 2 < all;
}
