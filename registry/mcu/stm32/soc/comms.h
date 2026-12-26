/* comms.h - serial ports, buses and watchdogs: their part of the state, their blocks and what they
 * wait for. chip.h explains the lists. */
#ifndef COMMS_H
#define COMMS_H

#ifdef CHIP_IS_G0
enum { USARTS = 3, SPIS = 2, I2CS = 2 };
#elif defined CHIP_IS_BIG
#define COMMS_BIG(...) __VA_ARGS__
enum { USARTS = 6, SPIS = 3, CANS = 3, I2CS = 4 }; /* RM table 370 */
#else
#define COMMS_BIG(...)
enum { USARTS = 5, SPIS = 3, CANS = 1, I2CS = 3 };
#endif
enum { USART_FIFO = 8 };

typedef struct usart {
    uint32_t cr1, cr2, cr3, brr, rtor;
    uint8_t presc;
    bool calls;      /* its interrupt */
    uint32_t flags;  /* those of ISR that something sets; the others follow from the rest */
    uint64_t bit_fs; /* 0 while it has no clock */

    uint16_t tx[USART_FIFO];
    uint8_t tx_count, sends; /* what it sends now, TX_.. */
    nh_time ends;            /* what it sends */
    bool on_wire;            /* the runtime carries it, and will say that it is over */
    bool preamble, breaks;   /* an idle frame or a break is still to be sent */

    uint32_t rx[USART_FIFO + 1]; /* a character, and its errors 16 bits higher */
    uint16_t last;               /* what RDR shows when it is empty */
    uint8_t rx_count;
    nh_time quiet; /* the end of the last character */
    bool cts, awaits_idle, awaits_limit;
} usart;

enum { SPI_FIFO = 4 /* bytes */ };

typedef struct spi {
    uint32_t cr1, cr2, crcpr;
    uint32_t flags; /* OVR, MODF */
    uint32_t last;  /* what DR shows when it is empty */
    uint32_t tx_count, rx_count;
    uint8_t tx[SPI_FIFO], rx[SPI_FIFO];
    uint64_t ends;                    /* cycle, of a frame that nobody hears */
    bool busy, calls, mosi, last_bit; /* the level of MOSI, and what it will be after the frame */
    bool on_wire;                     /* the runtime carries the frame, and will say that it is over */
    bool data_read, status_read;      /* the first step of clearing OVR, MODF */
    bool selected, holds;             /* as a target: it answers; its last bit stays until SCK is back at rest */
    bool astray;                      /* it was selected while the clock was not at rest */
    bool sck, sck_there, miso;        /* levels, and whether a pad has SCK */
    uint32_t sent, in, count;         /* the frame that goes out, the one that comes and how many of its bits */
    uint64_t chosen;                  /* the cycle in which NSS came */
    nh_time rose;                     /* the first edge of the last bit */
} spi;

enum { CAN_DEEP = 3, CAN_RAM_WORDS = 212 };

typedef struct can_fifo {
    uint8_t put, get, fill, acked;
} can_fifo;

typedef struct fdcan {
    uint32_t cccr, nbtp, dbtp, tdcr, test, rwd, rxgfc, xidam, txbc, ckdiv;
    uint32_t ir, ie, ils, ile, hpms;
    uint32_t ram[CAN_RAM_WORDS];
    uint64_t quantum;                                                       /* fs, 0 while it has no clock */
    can_fifo rx[2], events;                                                 /* what the message RAM holds */
    uint8_t stored;                                                         /* where the last frame went */
    uint8_t pending, cancels, tx_put, tx_get, txbto, txbcf, txbtie, txbcie; /* a bit for each buffer */
    uint8_t on_wire; /* the buffer that the runtime has, and one */
    uint8_t calls;   /* its two interrupts */
    uint8_t told;    /* what nh_listen() was told, see can_wire() */
    uint8_t rec, cel, lec, dlec;
    uint16_t tec;
    nh_time since;         /* INIT = 0 */
    bool joined;           /* it has seen the bus quiet, and takes part */
    bool pauses;           /* TXP: it leaves the bus to others after its own frame */
    bool off;              /* bus-off */
    bool noted;            /* that it went there */
    bool got_fd, got_fast; /* REDL and RBRS in PSR */
} fdcan;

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

typedef struct iwdg {
    struct {
        uint32_t pr, rlr, winr;
    } now, next;      /* `next` is what the program has written, while `updating` */
    uint8_t updating; /* bits of IWDG_SR */
    bool on, open;
    uint32_t count; /* the counter at the time `from` */
    nh_time from;
    uint64_t step; /* fs, 0 while it stands still */
} iwdg;

typedef struct wwdg {
    uint32_t cfr;
    uint8_t count; /* in the cycle `from` */
    bool on, warned, calls;
    uint64_t from, step;
} wwdg;

enum { USB_EPS = 8, USB_RAM_HALVES = 512 }; /* RM table 422 */

typedef struct usb {
    uint16_t ep[USB_EPS], ram[USB_RAM_HALVES];
    uint32_t cntr, istr, fnr, btable, bcdr; /* istr: without CTR and what comes with it */
    uint8_t daddr;
    uint8_t token, sends, takes; /* endpoint registers, and one: data for it are to come, its data await
                                  * the answer, its acknowledge is on the way */
    bool token_setup, takes_setup;
    uint8_t locks;   /* frames since the reset, up to two */
    nh_time traffic; /* the last sign of life of the computer */
    bool suspends;   /* the silence has been told */
    bool armed;      /* a reset has started the count of the frames */
    bool pulls, calls;
} usb;

enum { CRS_WAITS, CRS_EXPECTS, CRS_MISSES }; /* what its counter comes to next */

typedef struct crs {
    uint32_t cr, cfgr, isr;
    nh_time from; /* the last SYNC */
    uint8_t divided, next;
    bool started, calls;
} crs;

typedef struct comms {
    usart usart[USARTS];
    spi spi[SPIS];
    i2c i2c[I2CS];
    iwdg iwdg;
    wwdg wwdg;
#ifndef CHIP_IS_G0
    fdcan can[CANS];
    usb usb;
    crs crs;
#endif
} comms;

#ifdef CHIP_IS_G0
/* RM0444 table 5 and chapter 5.4 */
#define COMMS_BLOCKS(B)                                                                                                \
    B(USART1, 0x40013800, 0x400, APB2, 14, usart_kind, 0)                                                              \
    B(USART2, 0x40004400, 0x400, APB1, 17, usart_kind, 1)                                                              \
    B(LPUART1, 0x40008000, 0x400, APB1, 20, usart_kind, 2)                                                             \
    B(I2C1, 0x40005400, 0x400, APB1, 21, i2c_kind, 0)                                                                  \
    B(I2C2, 0x40005800, 0x400, APB1, 22, i2c_kind, 1)                                                                  \
    B(SPI1, 0x40013000, 0x400, APB2, 12, spi_kind, 0)                                                                  \
    B(SPI2, 0x40003800, 0x400, APB1, 14, spi_kind, 1)                                                                  \
    B(IWDG, 0x40003000, 0x400, FREE, 0, iwdg_kind, 0)                                                                  \
    B(WWDG, 0x40002c00, 0x400, APB1, 11, wwdg_kind, 0)
#define COMMS_CLOCKED(W) W(SPI1_END, spi_unheard, 0) W(SPI2_END, spi_unheard, 1) W(WWDG, wwdg_due, 0)
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define COMMS_TIMED(W) \
    W(USART1_TX, usart_send_due, 0) W(USART2_TX, usart_send_due, 1) W(LPUART1_TX, usart_send_due, 2) \
    W(USART1_RX, usart_receive_due, 0) W(USART2_RX, usart_receive_due, 1) W(LPUART1_RX, usart_receive_due, 2) \
    W(I2C1, i2c_due, 0) W(I2C2, i2c_due, 1) W(IWDG, iwdg_due, 0) W(IWDG_UPDATE, iwdg_updated, 0)
/* clang-format on */
#else

#define COMMS_BLOCKS(B)                                                                                                \
    B(USART1, 0x40013800, 0x400, APB2, 14, usart_kind, 0)                                                              \
    B(USART2, 0x40004400, 0x400, APB1, 17, usart_kind, 1)                                                              \
    B(USART3, 0x40004800, 0x400, APB1, 18, usart_kind, 2)                                                              \
    B(UART4, 0x40004c00, 0x400, APB1, 19, usart_kind, 3)                                                               \
    B(LPUART1, 0x40008000, 0x400, APB1_2, 0, usart_kind, 4)                                                            \
    COMMS_BIG(B(UART5, 0x40005000, 0x400, APB1, 20, usart_kind, 5))                                                    \
    B(I2C1, 0x40005400, 0x400, APB1, 21, i2c_kind, 0)                                                                  \
    B(I2C2, 0x40005800, 0x400, APB1, 22, i2c_kind, 1)                                                                  \
    B(I2C3, 0x40007800, 0x400, APB1, 30, i2c_kind, 2)                                                                  \
    COMMS_BIG(B(I2C4, 0x40008400, 0x400, APB1_2, 1, i2c_kind, 3))                                                      \
    B(SPI1, 0x40013000, 0x400, APB2, 12, spi_kind, 0)                                                                  \
    B(SPI2, 0x40003800, 0x400, APB1, 14, spi_kind, 1)                                                                  \
    B(SPI3, 0x40003c00, 0x400, APB1, 15, spi_kind, 2)                                                                  \
    B(FDCAN1, 0x40006400, 0x400, APB1, 25, can_kind, 0)                                                                \
    COMMS_BIG(B(FDCAN2, 0x40006800, 0x400, APB1, 25, can_kind, 1))                                                     \
    COMMS_BIG(B(FDCAN3, 0x40006c00, 0x400, APB1, 25, can_kind, 2))                                                     \
    B(CANRAM, 0x4000a400, 0x400 * CANS, APB1, 25, canram_kind, 0)                                                      \
    B(USB, 0x40005c00, 0x400, APB1, 23, usb_kind, 0)                                                                   \
    B(USBRAM, 0x40006000, 0x400, APB1, 23, usbram_kind, 0)                                                             \
    B(IWDG, 0x40003000, 0x400, FREE, 0, iwdg_kind, 0)                                                                  \
    B(WWDG, 0x40002c00, 0x400, APB1, 11, wwdg_kind, 0)

#define COMMS_CLOCKED(W)                                                                                               \
    W(SPI1_END, spi_unheard, 0) W(SPI2_END, spi_unheard, 1) W(SPI3_END, spi_unheard, 2) W(WWDG, wwdg_due, 0)
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define COMMS_TIMED(W) \
    W(USART1_TX, usart_send_due, 0) W(USART2_TX, usart_send_due, 1) W(USART3_TX, usart_send_due, 2) \
    W(UART4_TX, usart_send_due, 3) W(LPUART1_TX, usart_send_due, 4) \
    COMMS_BIG(W(UART5_TX, usart_send_due, 5)) COMMS_BIG(W(UART5_RX, usart_receive_due, 5)) \
    W(USART1_RX, usart_receive_due, 0) W(USART2_RX, usart_receive_due, 1) W(USART3_RX, usart_receive_due, 2) \
    W(UART4_RX, usart_receive_due, 3) W(LPUART1_RX, usart_receive_due, 4) \
    W(CAN1, can_due, 0) COMMS_BIG(W(CAN2, can_due, 1)) COMMS_BIG(W(CAN3, can_due, 2)) \
    W(I2C1, i2c_due, 0) W(I2C2, i2c_due, 1) W(I2C3, i2c_due, 2) \
    COMMS_BIG(W(I2C4, i2c_due, 3)) \
    W(IWDG, iwdg_due, 0) W(IWDG_UPDATE, iwdg_updated, 0) \
    W(USB_FRAME, usb_frame_missed, 0) W(USB_RESET, usb_reset_due, 0) W(CRS, crs_due, 0)
/* clang-format on */
#endif

#endif
