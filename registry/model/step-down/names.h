/* The names that makers give to these pins. */
#if !defined PIN_VIN
#if defined PIN_IN
#define PIN_VIN PIN_IN
#elif defined PIN_PVIN
#define PIN_VIN PIN_PVIN
#endif
#endif
#if !defined PIN_SW
#if defined PIN_LX
#define PIN_SW PIN_LX
#elif defined PIN_PH
#define PIN_SW PIN_PH
#elif defined PIN_VSW
#define PIN_SW PIN_VSW
#endif
#endif
#if !defined PIN_FB
#if defined PIN_VSENSE
#define PIN_FB PIN_VSENSE
#elif defined PIN_VFB
#define PIN_FB PIN_VFB
#elif defined PIN_FEEDBACK
#define PIN_FB PIN_FEEDBACK
#endif
#endif
#if !defined PIN_EN
#if defined PIN_EN_UVLO
#define PIN_EN PIN_EN_UVLO
#elif defined PIN_EN_SYNC
#define PIN_EN PIN_EN_SYNC
#elif defined PIN_CE
#define PIN_EN PIN_CE
#elif defined PIN_RUN
#define PIN_EN PIN_RUN
#elif defined PIN_ON_OFF
#define PIN_EN PIN_ON_OFF
#endif
#endif
#if !defined PIN_VIN && defined PIN_VCC
#define PIN_VIN PIN_VCC
#endif
#if !defined PIN_VIN && defined PIN_VBAT
#define PIN_VIN PIN_VBAT
#endif
#if !defined PIN_EN && defined PIN_SHDN
#define PIN_EN PIN_SHDN
#endif
#if !defined PIN_VOUT
#if defined PIN_OUT
#define PIN_VOUT PIN_OUT
#elif defined PIN_VO
#define PIN_VOUT PIN_VO
#endif
#endif
/* The pin whose resistor sets the frequency. */
#if !defined PIN_RT
#if defined PIN_RT_CLK
#define PIN_RT PIN_RT_CLK
#elif defined PIN_RT_SYNC
#define PIN_RT PIN_RT_SYNC
#elif defined PIN_FREQ
#define PIN_RT PIN_FREQ
#elif defined PIN_RON
#define PIN_RT PIN_RON
#elif defined PIN_FS
#define PIN_RT PIN_FS
#endif
#endif
/* A part with a fixed output looks at that. */
#if !defined PIN_FB && defined PIN_VOUT
#define PIN_FB PIN_VOUT
#endif
