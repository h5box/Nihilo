/* black_box.h - the last seconds of a device, for whoever has to find out what happened.
 *
 * The firmware tells it what it sees and what it does. A ring in RAM keeps the changes, also over a
 * reset, and gives them out as text over whatever brings bytes to a computer. `nihilo replay` plays
 * that text to the simulated device, whose firmware has the same box, and names the first moment at
 * which the two differ.
 *
 *     static const box_channel SEEN[] = {
 *         {"sw.pressed", "", BOX_INPUT, 1, 0},     a knob of the simulated device
 *         {"supply", "V", BOX_MEASURED, 1000, 20}, noted in mV, changes below 20 mV do not count
 *         {"alarm", "", BOX_STATE, 1, 0},
 *         {"term", "", BOX_COMMAND, 1, 0},         the terminal that sends it
 *     };
 *     BOX_ROOM(room, 512);
 *     static black_box box;
 *     box_begin(&box, room, sizeof room, SEEN, 4, hal_reset_reason());
 *     box_note(&box, 1, supply_mv);
 *
 * Not for interrupts: note from one place, the main loop. Something has to be noted once an hour,
 * whether it has changed or not, because the clock of hal.h wraps around.
 */
#ifndef BLACK_BOX_H
#define BLACK_BOX_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum {
    /* What the world does to the device: replayed. The name is that of a knob, `part.stimulus`. */
    BOX_INPUT,
    /* What the device measures: compared, give or take `step`. */
    BOX_MEASURED,
    /* A number of which every value is something of its own: compared exactly. */
    BOX_STATE,
    /* Text that a person or a program sends: replayed. The name is that of the terminal. */
    BOX_COMMAND,
    /* Text about what happened: compared exactly. */
    BOX_EVENT,
} box_kind;

typedef struct {
    const char *name; /* without blanks */
    const char *unit; /* SI, or "C" */
    box_kind kind;
    int32_t per_unit; /* 1000: values are noted in thousandths of the unit */
    int32_t step;     /* a change that is no larger is not kept */
} box_channel;

enum { BOX_CHANNELS = 30 };

typedef struct {
    uint32_t *room;
    const box_channel *channels;
    uint32_t entries;
    uint8_t count;
} black_box;

/* Memory that a start leaves as it is; 512 words hold some 240 changes. */
#define BOX_ROOM(name, words) static uint32_t name[words] __attribute__((section(".noinit"), aligned(4)))
/* So many words are needed for so many changes. */
#define BOX_WORDS(channels, changes) (15 + 2 * (channels) + 2 * (changes))

/* Goes on with what is in `room` if this firmware has left it there, else starts with nothing.
 * `cause` is what hal_reset_reason() says. False if there is no room for 8 changes, or if there are
 * more than BOX_CHANNELS: then nothing is kept. */
bool box_begin(black_box *b, uint32_t *room, size_t bytes, const box_channel *channels, uint8_t count, int cause);

void box_note(black_box *b, uint8_t channel, int32_t value);
/* Any bytes; four of them take the room of one change. */
void box_text(black_box *b, uint8_t channel, const char *text, size_t n);

/* After a fault: what led to it stays, whatever comes later, also over a reset. */
void box_stop(black_box *b);
void box_go_on(black_box *b);
bool box_stopped(const black_box *b);
/* Forgets everything. */
void box_empty(black_box *b);

/* Writes the box as text, up to 30 bytes for a change, with `put`, which may wait. `device` is a
 * name without blanks, `ask` the line that makes this firmware print its box, without its end:
 * the replay sends it. */
void box_print(const black_box *b, const char *device, const char *ask,
               void (*put)(void *to, const char *text, size_t n), void *to);

#endif
