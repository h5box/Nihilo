/* puppet.h - what the test (calls.c) and its firmware (puppet.c) agree on. */
#ifndef PUPPET_H
#define PUPPET_H

/* The functions of hal.h, and what else the firmware can be told to do. */
enum {
    CALL_NOTHING,
    CALL_MILLIS,
    CALL_MICROS,
    CALL_DELAY_US,
    CALL_SLEEP_MS,
    CALL_PIN_MODE,
    CALL_PIN_WRITE,
    CALL_PIN_READ,
    CALL_I2C_INIT,
    CALL_I2C_WRITE,
    CALL_I2C_READ,
    CALL_I2C_WRITE_READ, /* argument[4] bytes, to data[] behind those that are written */
    CALL_UART_INIT,
    CALL_UART_WRITE,
    CALL_UART_PUTS,
    CALL_UART_GET,
    CALL_PWM_SET,
    CALL_PULSES,
    CALL_PULSES_FROM, /* hal_pulses_from() with the complement of data[] */
    CALL_ADC_READ,
    CALL_SUPPLY_MV,
    CALL_RESET_REASON,
    CALL_WATCHDOG_START,
    CALL_WATCHDOG_FEED,
    CALL_UART_ALL,    /* hal_uart_get() into data[] until nothing is left; returns the number */
    CALL_INTERRUPTS,  /* off for so many us, busy, and in between nothing but hal_millis() */
    CALL_IDLE_MASKED, /* hal_idle() so many times with interrupts off */
    CALL_RETURN,      /* from main() */
    CALL_NOWHERE,     /* a jump to where there is no code */
    CALL_LOOP,        /* for ever */
};

enum { ARGUMENTS = 6, DATA = 512 };

#endif
