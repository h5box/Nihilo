/* The names that makers give to these pins. */
#if !defined PIN_T1IN
#if defined PIN_DIN1
#define PIN_T1IN PIN_DIN1
#define PIN_R1IN PIN_RIN1
#define PIN_R1OUT PIN_ROUT1
#else
#define PIN_T1IN PIN_DIN
#define PIN_R1IN PIN_RIN
#define PIN_R1OUT PIN_ROUT
#endif
#endif
#if !defined PIN_T2IN && defined PIN_DIN2
#define PIN_T2IN PIN_DIN2
#define PIN_R2IN PIN_RIN2
#define PIN_R2OUT PIN_ROUT2
#endif
