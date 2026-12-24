/* hal_comms.h - handles of the serial interfaces. */
#ifndef HAL_COMMS_H
#define HAL_COMMS_H

enum { HAL_USART1, HAL_USART2, HAL_USART3, HAL_UART4, HAL_UART5, HAL_LPUART1 };
enum { HAL_I2C1, HAL_I2C2, HAL_I2C3, HAL_I2C4 };

typedef struct {
    hal_pin sda, scl;
    uint8_t function_sda, function_scl, unit;
} hal_i2c;
typedef struct {
    hal_pin tx, rx;
    uint8_t function_tx, function_rx, unit;
} hal_uart;

#define HAL_I2C(sda, scl, unit)                                                                                        \
    ((hal_i2c){HAL_##sda, HAL_##scl, HAL_AF_##unit##_SDA_##sda, HAL_AF_##unit##_SCL_##scl, HAL_##unit})
#define HAL_UART(tx, rx, unit)                                                                                         \
    ((hal_uart){HAL_##tx, HAL_##rx, HAL_AF_##unit##_TX_##tx, HAL_AF_##unit##_RX_##rx, HAL_##unit})

#endif
