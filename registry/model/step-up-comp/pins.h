/* The names that makers give to the pins whose resistors set frequency and limit, besides those of
 * model/step-down/names.h. */
#if !defined PIN_RT
#if defined PIN_FSW
#define PIN_RT PIN_FSW
#elif defined PIN_FREQ_SYNC
#define PIN_RT PIN_FREQ_SYNC
#endif
#endif
#if defined PIN_ILIM
#define PIN_BOUND PIN_ILIM
#elif defined PIN_ILIMIT
#define PIN_BOUND PIN_ILIMIT
#endif
