/* The middle column of table 1 of the maker: kilohms at 0.1 mW. Between two rows the logarithm goes straight. */
#include "nh_math.h"
#include "nh_model.h"

typedef struct {
    double celsius;
    bool known;
} thermistor;

static double kilohms(double celsius) {
    static const double at[][2] = {{-40, 283.730}, {-30, 154.827}, {-20, 89.682}, {-10, 53.280}, {-5, 41.306},
                                   {0, 32.116},    {5, 25.152},    {10, 19.783},  {15, 15.652},  {20, 12.461},
                                   {25, 10.000},   {30, 8.047},    {35, 6.523},   {40, 5.318},   {45, 4.357},
                                   {50, 3.588},    {51, 3.453}};
    int i = 1;
    while (i < 16 && celsius > at[i][0])
        i++;
    const double share = (celsius - at[i - 1][0]) / (at[i][0] - at[i - 1][0]);
    return at[i - 1][1] * nh_pow(at[i][1] / at[i - 1][1], share);
}

static void look(nh_part *p, thermistor *t) {
    const double celsius = nh_stimulus(p, STIM_TEMPERATURE);
    if (!t->known || celsius != t->celsius) {
        t->known = true;
        t->celsius = celsius;
        nh_tune(p, ELEM_R_OHMS, 1e3 * kilohms(celsius));
    }
    nh_wake_at(p, nh_now(p) + 20 * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        look(p, state);
}
static void wake(nh_part *p, void *state) {
    look(p, state);
}

const nh_model thermistor_model = {
    .name = "thermistor", .state_size = sizeof(thermistor), .power = power, .wake = wake};
