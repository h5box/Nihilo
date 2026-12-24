/* Driver for sounders on any hal.h: plays notes while the program does something else. With
 * `mcu.pwm(tone) -- buzzer.drive` in the hardware source:
 *
 *     static const buzzer_note tune[] = {{BUZZER_E(7), 120}, {0, 40}, {BUZZER_G(7), 200}};
 *     static buzzer_state buzzer;
 *     buzzer_init(&buzzer, BOARD_TONE);
 *     buzzer_play(&buzzer, tune, 3);
 *     for (;;) {
 *         buzzer_update(&buzzer);
 *         ...
 *     }
 */
#ifndef BUZZER_H
#define BUZZER_H

#include "hal.h"

/* With 0 Hz it is a rest. Without one in between, two equal notes sound like a long one. */
typedef struct {
    uint16_t hertz;
    uint16_t ms;
} buzzer_note;

/* One for every sounder; what is in it is for the driver. */
typedef struct {
    hal_pwm out;
    const buzzer_note *next; /* NULL: nothing is being played */
    size_t left;
    uint32_t until; /* the running note lasts */
} buzzer_state;

/* Silence, whatever was before. */
void buzzer_init(buzzer_state *b, hal_pwm out);

/* Starts with the first note at once; what is still playing ends. The notes stay where they
 * are, so they have to be there until the last one has begun. */
void buzzer_play(buzzer_state *b, const buzzer_note *notes, size_t n);

/* Goes on to the next note when it is time, so call it every few milliseconds, best in the
 * loop of main(). A late call makes a note longer and the one after it shorter; the tune as a
 * whole keeps its time. Returns false when nothing is being played. */
bool buzzer_update(buzzer_state *b);

/* Silence. */
void buzzer_stop(buzzer_state *b);

/* The notes of octaves 0 to 8 in hertz; BUZZER_A(4) is 440, and S is for sharp. The MLT-8530
 * is loudest from E(7) to G(7), and 10 to 15 dB quieter an octave below that. */
#define BUZZER_C(octave) BUZZER_HERTZ(66976, octave)
#define BUZZER_CS(octave) BUZZER_HERTZ(70959, octave)
#define BUZZER_D(octave) BUZZER_HERTZ(75178, octave)
#define BUZZER_DS(octave) BUZZER_HERTZ(79649, octave)
#define BUZZER_E(octave) BUZZER_HERTZ(84385, octave)
#define BUZZER_F(octave) BUZZER_HERTZ(89402, octave)
#define BUZZER_FS(octave) BUZZER_HERTZ(94719, octave)
#define BUZZER_G(octave) BUZZER_HERTZ(100351, octave)
#define BUZZER_GS(octave) BUZZER_HERTZ(106318, octave)
#define BUZZER_A(octave) BUZZER_HERTZ(112640, octave)
#define BUZZER_AS(octave) BUZZER_HERTZ(119338, octave)
#define BUZZER_B(octave) BUZZER_HERTZ(126434, octave)
/* From sixteenths of a hertz in octave 8, rounded. */
#define BUZZER_HERTZ(of_octave_8, octave) (((of_octave_8) + (8 << (8 - (octave)))) >> (12 - (octave)))

#endif
