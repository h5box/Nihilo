/* comms.h - serial ports, buses and watchdogs: their part of the state, their blocks and what they
 * wait for. chip.h explains the lists. */
#ifndef COMMS_H
#define COMMS_H

#ifdef CHIP_IS_BIG
#define COMMS_BIG(line) line
enum { USARTS = 6 }; /* RM table 370 */
#else
#define COMMS_BIG(line)
enum { USARTS = 5 };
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

enum { SPIS = 3, SPI_FIFO = 4 /* bytes */ };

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
    bool off;              /* bus-off */
    bool got_fd, got_fast; /* REDL and RBRS in PSR */
} fdcan;

typedef struct comms {
    usart usart[USARTS];
    spi spi[SPIS];
    fdcan can;
} comms;

#define COMMS_BLOCKS(B)                                                                                                \
    B(USART1, 0x40013800, 0x400, APB2, 14, usart_kind, 0)                                                              \
    B(USART2, 0x40004400, 0x400, APB1, 17, usart_kind, 1)                                                              \
    B(USART3, 0x40004800, 0x400, APB1, 18, usart_kind, 2)                                                              \
    B(UART4, 0x40004c00, 0x400, APB1, 19, usart_kind, 3)                                                               \
    B(LPUART1, 0x40008000, 0x400, APB1_2, 0, usart_kind, 4)                                                            \
    COMMS_BIG(B(UART5, 0x40005000, 0x400, APB1, 20, usart_kind, 5))                                                    \
    B(I2C1, 0x40005400, 0x400, APB1, 21, absent, 0)                                                                    \
    B(I2C2, 0x40005800, 0x400, APB1, 22, absent, 1)                                                                    \
    B(I2C3, 0x40007800, 0x400, APB1, 30, absent, 2)                                                                    \
    B(SPI1, 0x40013000, 0x400, APB2, 12, spi_kind, 0)                                                                  \
    B(SPI2, 0x40003800, 0x400, APB1, 14, spi_kind, 1)                                                                  \
    B(SPI3, 0x40003c00, 0x400, APB1, 15, spi_kind, 2)                                                                  \
    B(FDCAN1, 0x40006400, 0x400, APB1, 25, can_kind, 0)                                                                \
    B(CANRAM, 0x4000a400, 0x400, APB1, 25, canram_kind, 0)                                                             \
    B(USB, 0x40005c00, 0x400, APB1, 23, absent, 0)                                                                     \
    B(USBRAM, 0x40006000, 0x400, APB1, 23, absent, 0)                                                                  \
    B(IWDG, 0x40003000, 0x400, FREE, 0, absent, 0)                                                                     \
    B(WWDG, 0x40002c00, 0x400, APB1, 11, absent, 0)

#define COMMS_CLOCKED(W) W(SPI1_END, spi_unheard, 0) W(SPI2_END, spi_unheard, 1) W(SPI3_END, spi_unheard, 2)
#define COMMS_TIMED(W)                                                                                                 \
    W(USART1_TX, usart_send_due, 0)                                                                                    \
    W(USART2_TX, usart_send_due, 1)                                                                                    \
    W(USART3_TX, usart_send_due, 2)                                                                                    \
    W(UART4_TX, usart_send_due, 3)                                                                                     \
    W(LPUART1_TX, usart_send_due, 4)                                                                                   \
    COMMS_BIG(W(UART5_TX, usart_send_due, 5))                                                                          \
    W(USART1_RX, usart_receive_due, 0)                                                                                 \
    W(USART2_RX, usart_receive_due, 1)                                                                                 \
    W(USART3_RX, usart_receive_due, 2)                                                                                 \
    W(UART4_RX, usart_receive_due, 3)                                                                                  \
    W(LPUART1_RX, usart_receive_due, 4) COMMS_BIG(W(UART5_RX, usart_receive_due, 5)) W(CAN1, can_due, 0)

#endif
