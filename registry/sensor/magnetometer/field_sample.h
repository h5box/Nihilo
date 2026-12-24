/* What every driver of a sensor of fields hands out, along the axes drawn on the chip. 1 gauss is
 * 100 000 of these, 1 mT a million, and the field of the earth 25 000 to 65 000. */
#ifndef FIELD_SAMPLE_H
#define FIELD_SAMPLE_H

#include <stdint.h>

typedef struct {
    int32_t nanotesla[3];
} field_sample;

#endif
