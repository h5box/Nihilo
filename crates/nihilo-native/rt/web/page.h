/* page.h - between the files that are only in a page. */
#ifndef NH_WEB_PAGE_H
#define NH_WEB_PAGE_H

#include "nh_model.h"

#include <stddef.h>
#include <stdint.h>

/* The longest request. What a scenario sends or fills into a memory has to fit. */
#define NH_PAGE_IN (1 << 20)
extern uint8_t nh_page_in[NH_PAGE_IN];
extern size_t nh_page_in_at;
extern uint8_t *nh_page_out;
extern size_t nh_page_out_size;

/* How often each pin was driven while nh_clocked. */
extern bool nh_clocked;
extern uint64_t *nh_page_edges;

/* Pins at which the page listens for a tone. */
#define NH_TONES 8
bool nh_tone_watch(int pin);
/* Hertz at this pin at time t, 0 for silence, and the share of a period for which it is high. */
double nh_tone(int pin, nh_time t, double *duty);

#endif
