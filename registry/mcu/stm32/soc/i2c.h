/* i2c.h - the state of an I2C controller, see i2c.c */
#ifndef I2C_H
#define I2C_H

typedef struct i2c {
    uint32_t cr1, cr2, timingr;
    uint32_t own[2]; /* OAR1, OAR2 */
    uint32_t flags;  /* those of ISR that something sets */
    uint8_t phase, clock, kind;
    uint8_t shift, txdr, rxdr;
    uint8_t left, asked;         /* bytes that are still to come, and the last NBYTES */
    bool tx_full, reads, nack;   /* `nack` is what SDA said when somebody else had it */
    bool refused;                /* the target has not acknowledged: STOP is next */
    bool scl_low, sda_low, busy; /* what it drives; between a START and a STOP of anybody */
    bool calls[2];               /* its interrupts, for events and for errors */
    nh_time fell, free;          /* its last falling edge of SCL; from when on a START may come */
} i2c;

#endif
