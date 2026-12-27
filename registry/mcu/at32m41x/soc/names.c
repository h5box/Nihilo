/* names.c - how Artery calls what rtc.c and watchdog.c complain about, and where its manual says so */
#define SAY_RTC "ERTC"
#define SAY_RTC_NO_DAY "ERTC_TIME and ERTC_DATE are set to 0x%06x and 0x%06x, which is no time of any day"
#define SAY_RTC_CR "what is set in ERTC_CTRL beside the wake-up timer, DREN and BPR"
#define SAY_WUCKSEL_LATE "WATCLK in ERTC_CTRL takes a new value only while WATWF in ERTC_STS is set (RM 17.3.3)"
#define SAY_WUTR_ZERO                                                                                                  \
    "ERTC_WAT = 0 with half of the clock: an STM32F405 does not allow it, and Artery's manual is silent about it"
#define SAY_RTC_PROTECTED "ERTC is written while BPWEN in PWC_CTRL protects it (RM 17.3.2)"
#define SAY_RTC_KEYS "a register of ERTC is written without the keys 0xca and 0x53 in ERTC_WP (RM 17.3.2)"
#define SAY_WUTR_LATE "ERTC_WAT takes a new value only while WATWF in ERTC_STS is set (RM 17.3.3)"
#define SAY_CALENDAR_RUNS "the calendar of ERTC is written while IMF in ERTC_STS is not set (RM 17.3.2)"
#define SAY_RTC_MORE "an alarm, a timestamp or a correction of ERTC"
#define SAY_IWDG "WDT"
#define SAY_WWDG "WWDT"
#define SAY_IWDG_KEY "a register of WDT is written without the key 0x5555 before it (RM 16.3): it keeps its value"
#define SAY_IWDG_BUSY                                                                                                  \
    "a register of WDT is written while WDT_STS says that it is still taking over the value before (RM 16.5.4)"
