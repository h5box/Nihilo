/* Times of HC logic: a catalog gives them at 4.5 V and at 2 V, and in between they go with 1 / volts. */
#ifndef HC_TIME_H
#define HC_TIME_H

#include "nh_model.h"

static inline nh_time hc_time(nh_part *p, int at_4v5, int at_2v) {
    double share = (1 / nh_volts(p, PIN_VCC) - 1 / 4.5) / (1 / 2.0 - 1 / 4.5);
    double seconds = nh_param(p, at_4v5) + (nh_param(p, at_2v) - nh_param(p, at_4v5)) * (share < 0   ? 0
                                                                                         : share > 1 ? 1
                                                                                                     : share);
    return (nh_time)(seconds * 1e12 + 0.5);
}

/* The guaranteed frequency rises about evenly with the supply. */
static inline void hc_check_clock(nh_part *p, const char *name, nh_time period, bool *told) {
    double volts = nh_volts(p, PIN_VCC), share = (volts - 2) / 2.5;
    double low = nh_param(p, PARAM_FASTEST_2V), high = nh_param(p, PARAM_FASTEST_4V5);
    double most = low + (high - low) * (share < 0 ? 0 : share > 1 ? 1 : share);
    if (*told || (double)period * most > 0.999e12)
        return;
    *told = true;
    nh_fault(p, "%s runs at %.1f MHz: at %.1f V the limit is %.1f MHz", name, 1e6 / (double)period, volts, most / 1e6);
}

#endif
