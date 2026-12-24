/* replay.c - plays the commands of a record to the bodies of `machine`, once for each set of values
 * that the joints might have. See crates/nihilo-motion/src/identify.rs, which asks.
 *
 * Doubles on standard input: how many joints, samples and sets, and the longest step; the link of each
 * joint; the time of each sample; the commands, sample by sample; the angles at the start; then the sets,
 * VALUES for each joint. Answers with the angles of each set, sample by sample. */
#include "nh_bodies.h"
#include "nh_reduced.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern const nh_machine machine;

#ifdef _WIN32
/* The numbers as they are: see crates/nihilo-native/rt/windows/stdio.h. */
#define QUESTION nh_binary(0)
#define ANSWER nh_binary(1)
#else
#define QUESTION stdin
#define ANSWER stdout
#endif

/* kp, all damping, dry friction, rotor, delay, 1 / rate, 1 / change, 1 / most torque of the loop,
 * share that the gear loses */
enum { VALUES = 9 };

static FILE *question, *answer;

static double *read_some(size_t count) {
    double *out = malloc((count ? count : 1) * sizeof *out);
    if (!out || fread(out, sizeof *out, count, question) != count) {
        fprintf(stderr, "the question is not complete\n");
        exit(1);
    }
    return out;
}

static double inverse(double x) {
    return x > 0 ? 1 / x : 0;
}

int main(void) {
    question = QUESTION;
    answer = ANSWER;
    const char *wrong = nh_bodies_check(&machine);
    if (wrong) {
        fprintf(stderr, "%s\n", wrong);
        return 1;
    }
    double *head = read_some(4);
    int joints = (int)head[0], samples = (int)head[1], sets = (int)head[2];
    double *link = read_some(joints), *time = read_some(samples), *command = read_some((size_t)samples * joints),
           *start = read_some(joints);

    static nh_link links[NH_LINKS];
    memcpy(links, machine.link, machine.links * sizeof *links);
    nh_machine m = machine;
    m.link = links;
    nh_bodies *b = malloc(nh_bodies_size(&m));
    double *seen = malloc(joints * sizeof *seen);
    if (!b || !seen)
        return 1;
    for (int set = 0; set < sets; set++) {
        static nh_reduced joint[NH_LINKS];
        static nh_reduced_state state[NH_LINKS];
        double *v = read_some((size_t)joints * VALUES);
        memset(state, 0, sizeof state);
        for (int j = 0; j < joints; j++) {
            const double *x = v + j * VALUES;
            nh_link *l = &links[(int)link[j]];
            /* Of joint and motor, taken before the gear, and at the end of the step, whatever its length. */
            l->rotor_damping = x[1];
            l->rotor_friction = x[2];
            l->damping = l->friction = 0;
            l->rotor = x[3];
            l->ratio = 1;
            l->efficiency = l->efficiency_back = 1 - x[8];
            l->stiffness = 0;
            joint[j] = (nh_reduced){
                .kp = x[0], .delay = x[4], .rate = inverse(x[5]), .change = inverse(x[6]), .most = inverse(x[7])};
        }
        nh_bodies_start(&m, b);
        for (int j = 0; j < joints; j++)
            nh_bodies_place(&m, b, (int)link[j], start[j], 0);
        fwrite(start, sizeof *start, joints, answer);
        /* All steps have the same length; what lies between two of them is a line. */
        double h = head[3], now = time[0];
        int64_t steps = 0;
        int told = 0;
        for (int k = 1; k < samples; k++) {
            while (now < time[k]) {
                while (told + 1 < samples && time[told + 1] <= now + 1e-9)
                    told++;
                for (int j = 0; j < joints; j++) {
                    const nh_link_state *s = &b->link[(int)link[j]];
                    seen[j] = s->angle;
                    nh_bodies_motor(
                        b, (int)link[j],
                        nh_reduced_step(&joint[j], &state[j], command[told * joints + j], s->angle, s->speed, 1, h));
                }
                nh_bodies_step(&m, b, h);
                now = time[0] + ++steps * h;
            }
            double back = (now - time[k]) / h;
            for (int j = 0; j < joints; j++) {
                double after = b->link[(int)link[j]].angle, angle = after + back * (seen[j] - after);
                fwrite(&angle, sizeof angle, 1, answer);
            }
        }
        free(v);
    }
    return fflush(answer) ? 1 : 0;
}
