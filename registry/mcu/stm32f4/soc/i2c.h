/* i2c.h - the state of an I2C block in i2c.c. */
#ifndef I2C_H
#define I2C_H

typedef struct i2c {
    uint32_t cr1, cr2, oar1, oar2, sr1, sr2, ccr, trise;
    uint32_t txdr, rxdr, shift, pec;
    uint32_t read_flags; /* SR1 as it was last read */
    uint8_t state, job, stage;
    uint8_t bit;             /* rising edges of SCL in the present byte */
    bool scl, sda;           /* levels on the wires */
    bool pull_scl, pull_sda; /* what the block holds low */
    bool placed;             /* SDA has its level for the present pulse */
    bool answered;           /* the last byte sent was acknowledged */
    bool next_ack;           /* for the byte after the present one, see POS */
    bool loaded;             /* the shift register waits for the clock */
    bool refused;            /* the last byte was not acknowledged, by whoever took it */
    bool full;               /* the shift register holds a byte that DR has no room for */
    bool selected;           /* by a 10-bit address */
    bool late;               /* as a target that may not stretch: DR has had nothing for this byte */
    bool calls[2];           /* its interrupts, for events and errors */
    uint64_t since;          /* start of the present phase of SCL */
    uint64_t free_at;        /* when the next START may come */
} i2c;

#endif
