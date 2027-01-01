/* One visit to the server: the radio gets its supply, joins, asks, and loses its supply again. */
#ifndef FETCH_H
#define FETCH_H

#include "page.h"
#include "settings.h"

/* Before anything else: the radio is off, and its lines are. */
void fetch_init(void);
/* `button` is "", "left" or "right". NULL: `to` is the new page and `*wait_s` the time until the next visit, which the
 * server has asked for. Otherwise what went wrong, in words for people, and both are as before. Up to a minute. */
const char *fetch(const settings *s, const char *button, uint32_t cell_mv, page *to, uint32_t *wait_s);

#endif
