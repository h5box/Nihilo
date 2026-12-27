/* The two points at which a Hall switch changes its output, from the parameters that `hall.c` names. */
#include "nh_model.h"
#include <math.h>

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * (double)NH_S);
}

/* What of the range the stimulus from -1 to 1 asks for. */
static double within(double least, double usual, double most, double at) {
    return usual + at * (at < 0 ? usual - least : most - usual);
}

/* Whether a magnet has worked on the output once the field has done so, which until now it had or not. */
static bool answer(nh_part *p, bool near, double field) {
    double at = nh_stimulus(p, STIM_THRESHOLD);
    if (nh_param(p, PARAM_EITHER) > 0)
        field = fabs(field);
    if (near)
        return field >= within(nh_param(p, PARAM_RELEASE_LEAST), nh_param(p, PARAM_RELEASE),
                               nh_param(p, PARAM_RELEASE_MOST), at);
    return field >
           within(nh_param(p, PARAM_OPERATE_LEAST), nh_param(p, PARAM_OPERATE), nh_param(p, PARAM_OPERATE_MOST), at);
}
