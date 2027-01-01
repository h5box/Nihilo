/* Moves the bodies of `machine` as the lines on standard input say, for the tests. */
#include "nh_acts.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern const nh_machine machine;
extern const nh_act acts[];
extern const int acts_count;

/* A loop that holds an angle, as MuJoCo's <position>. */
static struct {
    double kp, kd, to, most;
} servo[NH_LINKS];

static nh_bodies *b;

static double number(void) {
    char word[64];
    if (scanf("%63s", word) != 1) {
        fprintf(stderr, "a number is missing\n");
        exit(1);
    }
    return strtod(word, NULL);
}

static void numbers(double *out, int n) {
    for (int i = 0; i < n; i++)
        out[i] = number();
}

static void say(const double *x, int n) {
    for (int i = 0; i < n; i++)
        printf("%.17g%c", x[i], i + 1 < n ? ' ' : '\n');
    if (n == 0)
        printf("\n");
}

static void steps(long count, double h) {
    for (long i = 0; i < count; i++) {
        for (int k = 0; k < machine.links; k++) {
            if (servo[k].most <= 0)
                continue;
            double t = servo[k].kp * (servo[k].to - b->link[k].rotor_angle) - servo[k].kd * b->link[k].rotor_speed;
            t = t > servo[k].most ? servo[k].most : t < -servo[k].most ? -servo[k].most : t;
            nh_bodies_motor(b, k, t / machine.link[k].ratio);
        }
        nh_bodies_step(&machine, b, h);
    }
}

int main(void) {
    const char *wrong = nh_bodies_check(&machine);
    if (wrong) {
        fprintf(stderr, "%s\n", wrong);
        return 1;
    }
    size_t size = nh_bodies_size(&machine);
    b = malloc(size);
    nh_bodies *kept = malloc(size);
    nh_bodies_start(&machine, b);
    char what[32];
    while (scanf("%31s", what) == 1) {
        double x[13];
        if (!strcmp(what, "start")) {
            nh_bodies_start(&machine, b);
            memset(servo, 0, sizeof servo);
        } else if (!strcmp(what, "place")) {
            numbers(x, 3);
            nh_bodies_place(&machine, b, (int)x[0], x[1], x[2]);
        } else if (!strcmp(what, "rotor")) {
            numbers(x, 3);
            b->link[(int)x[0]].rotor_angle = x[1];
            b->link[(int)x[0]].rotor_speed = x[2];
        } else if (!strcmp(what, "free")) {
            nh_link_state *s = &b->link[(int)number()];
            numbers(s->at, 3);
            numbers(s->turn, 4);
            numbers(s->velocity, 3);
            numbers(s->spin, 3);
        } else if (!strcmp(what, "motor")) {
            numbers(x, 2);
            nh_bodies_motor(b, (int)x[0], x[1]);
        } else if (!strcmp(what, "servo")) {
            numbers(x, 5);
            servo[(int)x[0]].kp = x[1];
            servo[(int)x[0]].kd = x[2];
            servo[(int)x[0]].to = x[3];
            servo[(int)x[0]].most = x[4];
        } else if (!strcmp(what, "block")) {
            numbers(x, 2);
            nh_bodies_block(b, (int)x[0], x[1]);
        } else if (!strcmp(what, "push")) {
            numbers(x, 10);
            nh_bodies_push(b, (int)x[0], x + 1, x + 4, x + 7);
        } else if (!strcmp(what, "load")) {
            numbers(x, 5);
            nh_bodies_load(b, (int)x[0], x[1], x + 2);
        } else if (!strcmp(what, "step")) {
            numbers(x, 2);
            steps((long)x[0], x[1]);
        } else if (!strcmp(what, "play")) {
            /* From second x[0], so many steps of so many microseconds. */
            numbers(x, 3);
            uint64_t us = (uint64_t)x[2], now = (uint64_t)(x[0] * 1e6 + 0.5);
            for (long i = 0; i < (long)x[1]; i++, now += us) {
                nh_acts_tell(acts, acts_count, now * 1000000, b);
                nh_bodies_step(&machine, b, (double)us * 1e-6);
            }
        } else if (!strcmp(what, "turns")) {
            numbers(x, 2);
            nh_bodies_rotor(b, (int)x[0], x[1]);
        } else if (!strcmp(what, "twist")) {
            numbers(x, 2);
            nh_bodies_twist(b, (int)x[0], x[1]);
        } else if (!strcmp(what, "keep")) {
            memcpy(kept, b, size);
        } else if (!strcmp(what, "back")) {
            memcpy(b, kept, size);
        } else if (!strcmp(what, "acceleration")) {
            double a[NH_LINKS * 2 + 6];
            say(a, nh_bodies_acceleration(&machine, b, a));
        } else if (!strcmp(what, "angles")) {
            for (int k = 0; k < machine.links; k++)
                printf("%.17g ", b->link[k].angle);
            printf("\n");
        } else if (!strcmp(what, "link")) {
            const nh_link_state *s = &b->link[(int)number()];
            double all[] = {s->angle,   s->speed,  s->rotor_angle, s->rotor_speed,
                            s->stopped, s->rubbed, s->passed,      s->given};
            say(all, 8);
        } else if (!strcmp(what, "pinched")) {
            say(&b->link[(int)number()].pinched, 1);
        } else if (!strcmp(what, "shaft")) {
            int k = (int)number();
            nh_bodies_shaft(&machine, b, k, &x[0], &x[1]);
            say(x, 2);
        } else if (!strcmp(what, "feel")) {
            double inertia[NH_LINKS], acceleration[NH_LINKS];
            nh_bodies_feel(&machine, b, number(), inertia, acceleration);
            say(inertia, machine.links);
            say(acceleration, machine.links);
        } else if (!strcmp(what, "drive")) {
            /* A motor of so many ohms at so many volts, solved every `small` seconds. */
            int k = (int)number();
            numbers(x, 5);
            double volts = x[0], ohms = x[1], kt = x[2], h = x[4] / (long)(x[4] / x[3] + 0.5), angle, speed;
            for (long i = (long)number(); i > 0; i--) {
                nh_lent lent[NH_LINKS];
                nh_bodies_lend(&machine, b, x[4], lent);
                angle = lent[k].angle, speed = lent[k].speed;
                for (double t = 0; t < x[4] - 0.5 * h; t += h) {
                    speed += h * (lent[k].torque + kt * (volts - kt * speed) / ohms) / lent[k].inertia;
                    angle += h * speed;
                }
                nh_bodies_take(b, x[4], k, &lent[k], speed);
                nh_bodies_step(&machine, b, x[4]);
                double after;
                nh_bodies_shaft(&machine, b, k, &angle, &after);
                x[5] = after - speed;
            }
            say(&x[5], 1);
        } else if (!strcmp(what, "poses")) {
            double at[NH_LINKS][3], turn[NH_LINKS][4];
            nh_bodies_poses(&machine, b, at, turn);
            for (int k = 0; k < machine.links; k++)
                printf("%.17g %.17g %.17g %.17g %.17g %.17g %.17g ", at[k][0], at[k][1], at[k][2], turn[k][0],
                       turn[k][1], turn[k][2], turn[k][3]);
            printf("\n");
        } else if (!strcmp(what, "rod")) {
            printf("%.17g\n", nh_bodies_rod(&machine, b, (int)number()));
        } else if (!strcmp(what, "touch")) {
            numbers(x, 1);
            nh_bodies_touch(&machine, b, (int)x[0], -1, x + 1);
            say(x + 1, 3);
        } else if (!strcmp(what, "press")) {
            /* One link, or -1, on another: both ways. */
            numbers(x, 2);
            x[2] = 0;
            for (int p = 0; p < machine.pads; p++)
                for (int q = 0; q < machine.blocks; q++) {
                    int a = machine.pad[p].link, c = machine.block[q].link;
                    if ((a == (int)x[0] && c == (int)x[1]) || (a == (int)x[1] && c == (int)x[0]))
                        x[2] += nh_bodies_press(&machine, b, p, q);
                }
            say(x + 2, 1);
        } else if (!strcmp(what, "energy")) {
            nh_bodies_energy(&machine, b, &x[0], &x[1]);
            say(x, 2);
        } else if (!strcmp(what, "unsolved")) {
            printf("%u\n", b->unsolved);
        } else {
            fprintf(stderr, "what is `%s`?\n", what);
            return 1;
        }
    }
    free(b);
    free(kept);
    return 0;
}
