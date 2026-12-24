/* comms.h - serial ports, buses and watchdogs: their part of the state, their blocks and what they
 * wait for. chip.h explains the lists. */
#ifndef COMMS_H
#define COMMS_H

typedef struct comms {
    uint8_t none; /* nothing is modelled yet */
} comms;

#define COMMS_BLOCKS(B)                                                                                                \
    B(USART1, 0x40013800, 0x400, APB2, 14, absent, 0)                                                                  \
    B(USART2, 0x40004400, 0x400, APB1, 17, absent, 1)                                                                  \
    B(USART3, 0x40004800, 0x400, APB1, 18, absent, 2)                                                                  \
    B(UART4, 0x40004c00, 0x400, APB1, 19, absent, 3)                                                                   \
    B(LPUART1, 0x40008000, 0x400, APB1_2, 0, absent, 4)                                                                \
    B(I2C1, 0x40005400, 0x400, APB1, 21, absent, 0)                                                                    \
    B(I2C2, 0x40005800, 0x400, APB1, 22, absent, 1)                                                                    \
    B(I2C3, 0x40007800, 0x400, APB1, 30, absent, 2)                                                                    \
    B(SPI1, 0x40013000, 0x400, APB2, 12, absent, 0)                                                                    \
    B(SPI2, 0x40003800, 0x400, APB1, 14, absent, 1)                                                                    \
    B(SPI3, 0x40003c00, 0x400, APB1, 15, absent, 2)                                                                    \
    B(FDCAN1, 0x40006400, 0x400, APB1, 25, absent, 0)                                                                  \
    B(CANRAM, 0x4000a400, 0x400, APB1, 25, absent, 0)                                                                  \
    B(USB, 0x40005c00, 0x400, APB1, 23, absent, 0)                                                                     \
    B(USBRAM, 0x40006000, 0x400, APB1, 23, absent, 0)                                                                  \
    B(IWDG, 0x40003000, 0x400, FREE, 0, absent, 0)                                                                     \
    B(WWDG, 0x40002c00, 0x400, APB1, 11, absent, 0)

#define COMMS_CLOCKED(W)
#define COMMS_TIMED(W)

#endif
