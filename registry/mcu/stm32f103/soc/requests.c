/* requests.c - which requests the channels of DMA1 hear, RM table 57. Those of one channel come together in a gate
 * (RM figure 23), so that a channel serves whoever asks, and a program lets only one of them ask. */

static const uint8_t channel_requests[DMA_CHANNELS][7] = {
    {REQ_ADC1, REQ_TIM2_CH3, REQ_TIM4_CH1},
    {REQ_SPI1_RX, REQ_USART1_TX + 2, REQ_TIM1_CH1, REQ_TIM2_UP, REQ_TIM3_CH3},
    {REQ_SPI1_TX, REQ_USART1_RX + 2, REQ_TIM1_CH2, REQ_TIM3_CH4, REQ_TIM3_UP},
    {REQ_SPI1_RX + 1, REQ_USART1_TX, REQ_I2C1_TX + 1, REQ_TIM1_CH4, REQ_TIM1_TRIG, REQ_TIM1_COM, REQ_TIM4_CH2},
    {REQ_SPI1_TX + 1, REQ_USART1_RX, REQ_I2C1_RX + 1, REQ_TIM1_UP, REQ_TIM2_CH1, REQ_TIM4_CH3},
    {REQ_USART1_RX + 1, REQ_I2C1_TX, REQ_TIM1_CH3, REQ_TIM3_CH1, REQ_TIM3_TRIG},
    {REQ_USART1_TX + 1, REQ_I2C1_RX, REQ_TIM2_CH2, REQ_TIM2_CH4, REQ_TIM4_UP},
};

/* The one that is there, or 0 */
static uint32_t request_of(const chip *c, int channel) {
    for (int i = 0; i < 7; i++) {
        uint32_t request = channel_requests[channel][i];
        if (request && (c->dma.asks[request >> 5] | c->dma.pulses[request >> 5]) >> (request & 31) & 1)
            return request;
    }
    return REQ_NONE;
}

static uint32_t dma_left(const chip *c, int request) {
    for (int k = 0; k < DMA_CHANNELS; k++)
        for (int i = 0; i < 7; i++)
            if (channel_requests[k][i] == request && c->dma.ccr[k] & 1)
                return c->dma.left[k];
    return ~0u;
}
