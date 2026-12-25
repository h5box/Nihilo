/* requests_g0.h - inputs of the request multiplexer of the STM32G031, RM0444 table 55 */
#ifndef REQUESTS_H
#define REQUESTS_H

enum {
    DMA_ADC1 = 5,
    DMA_I2C1_RX = 10,
    DMA_I2C1_TX,
    DMA_I2C2_RX,
    DMA_I2C2_TX,
    DMA_LPUART1_RX,
    DMA_LPUART1_TX,
    DMA_SPI1_RX,
    DMA_SPI1_TX,
    DMA_SPI2_RX,
    DMA_SPI2_TX,
    DMA_TIM1_CH1, /* the four channels of a timer follow each other */
    DMA_TIM1_TRIG = 24,
    DMA_TIM1_UP,
    DMA_TIM2_CH1,
    DMA_TIM2_TRIG = 30,
    DMA_TIM2_UP,
    DMA_TIM3_CH1,
    DMA_TIM3_TRIG = 36,
    DMA_TIM3_UP,
    DMA_TIM16_CH1 = 44,
    DMA_TIM16_COM,
    DMA_TIM16_UP,
    DMA_TIM17_CH1,
    DMA_TIM17_COM,
    DMA_TIM17_UP,
    DMA_USART1_RX,
    DMA_USART1_TX,
    DMA_USART2_RX,
    DMA_USART2_TX,
};

#endif
