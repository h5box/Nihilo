/* eye.h - what stands on a display. */
#ifndef NIHILO_EYE_H
#define NIHILO_EYE_H

#include "nh_model.h"

#define NH_READ_BYTES 4096
/* What stands on this picture in the letters of `font`: lines from the top down, and those of one height from left
 * to right, with an end after each but the last. It holds until the next call. */
const char *nh_read_picture(const nh_frame *picture, const nh_font *font);

#endif
