/* A program on Artery's own library for the AT32M412 and M416: clocks, buses, a scan, a pulse, frames of CAN, the
 * flash, a deep sleep and both watchdogs. What it says is held against what the parts around it hold and the manual
 * promises; the library is by people who have never seen our models. system_clock_config() is that of their template.
 */
#include "at32m412_416_clock.h"
#include "i2c_application.h"
#include <stdbool.h>

enum { MEMORY = 0x51 << 1, NOBODY = 0x2c << 1, SETTINGS = 0x0801f800 };

static i2c_handle_type i2c;
static volatile uint32_t ticks;
static volatile int wakes;

void __libc_init_array(void) {}
void SysTick_Handler(void) {
    ticks++;
}
void I2C1_EVT_IRQHandler(void) {
    i2c_evt_irq_handler(&i2c);
}
void I2C1_ERR_IRQHandler(void) {
    i2c_err_irq_handler(&i2c);
}
void DMA1_Channel1_IRQHandler(void) {
    i2c_dma_tx_irq_handler(&i2c);
}
void DMA1_Channel2_IRQHandler(void) {
    i2c_dma_rx_irq_handler(&i2c);
}
void WWDT_IRQHandler(void) {
    wwdt_flag_clear();
    wakes++;
}

static void beat(void) {
    SysTick_Config(system_core_clock / 1000);
}
static void delay(uint32_t ms) {
    for (uint32_t since = ticks; ticks - since <= ms;) {
    }
}

static void out(const char *t) {
    while (*t) {
        while (usart_flag_get(USART1, USART_TDBE_FLAG) == RESET) {
        }
        usart_data_transmit(USART1, (uint16_t)*t++);
    }
}
static void num(const char *name, uint32_t v) {
    char b[12];
    int i = 11;
    b[11] = 0;
    do
        b[--i] = (char)('0' + v % 10);
    while (v /= 10);
    out(name);
    out("=");
    out(b + i);
    out("\n");
}

static bool same(const uint8_t *a, const uint8_t *b, uint32_t n) {
    while (n && *a == *b)
        a++, b++, n--;
    return !n;
}

static void pin(gpio_type *port, uint32_t pins, gpio_mode_type mode, gpio_output_type type, uint32_t mux) {
    gpio_init_type g;
    gpio_default_para_init(&g);
    g.gpio_pins = pins;
    g.gpio_mode = mode;
    g.gpio_out_type = type;
    g.gpio_drive_strength = GPIO_DRIVE_STRENGTH_STRONGER;
    for (uint32_t i = 0; mode == GPIO_MODE_MUX && i < 16; i++)
        if (pins >> i & 1)
            gpio_pin_mux_config(port, (gpio_pins_source_type)i, (gpio_mux_sel_type)mux);
    gpio_init(port, &g);
}
static void dma(dma_channel_type *channel, dmamux_channel_type *mux, dmamux_requst_id_sel_type request, uint32_t reg,
                const volatile void *memory, uint16_t n, bool out, bool half) {
    dma_init_type d;
    dma_default_para_init(&d);
    d.peripheral_base_addr = reg;
    d.memory_base_addr = (uint32_t)memory;
    d.direction = out ? DMA_DIR_MEMORY_TO_PERIPHERAL : DMA_DIR_PERIPHERAL_TO_MEMORY;
    d.buffer_size = n;
    d.memory_inc_enable = TRUE;
    d.peripheral_data_width = half ? DMA_PERIPHERAL_DATA_WIDTH_HALFWORD : DMA_PERIPHERAL_DATA_WIDTH_BYTE;
    d.memory_data_width = half ? DMA_MEMORY_DATA_WIDTH_HALFWORD : DMA_MEMORY_DATA_WIDTH_BYTE;
    dma_reset(channel);
    dma_init(channel, &d);
    dmamux_init(mux, request);
    dma_channel_enable(channel, TRUE);
}

static void serial(void) {
    crm_periph_clock_enable(CRM_USART1_PERIPH_CLOCK, TRUE);
    usart_init(USART1, 115200, USART_DATA_8BITS, USART_STOP_1_BIT);
    usart_transmitter_enable(USART1, TRUE);
    usart_enable(USART1, TRUE);
    pin(GPIOA, GPIO_PINS_9, GPIO_MODE_MUX, GPIO_OUTPUT_PUSH_PULL, 7);
}

/* The part on the bus answers each byte with the one before it. */
static void spi_works(void) {
    static uint8_t send[6] = {0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc}, got[8];
    crm_periph_clock_enable(CRM_SPI1_PERIPH_CLOCK, TRUE);
    gpio_bits_set(GPIOB, GPIO_PINS_0);
    pin(GPIOB, GPIO_PINS_0, GPIO_MODE_OUTPUT, GPIO_OUTPUT_PUSH_PULL, 0);
    pin(GPIOB, GPIO_PINS_3 | GPIO_PINS_4 | GPIO_PINS_5, GPIO_MODE_MUX, GPIO_OUTPUT_PUSH_PULL, 5);
    spi_init_type s;
    spi_default_para_init(&s);
    s.transmission_mode = SPI_TRANSMIT_FULL_DUPLEX;
    s.master_slave_mode = SPI_MODE_MASTER;
    s.mclk_freq_division = SPI_MCLK_DIV_256;
    s.cs_mode_selection = SPI_CS_SOFTWARE_MODE;
    spi_init(SPI1, &s);
    spi_enable(SPI1, TRUE);
    gpio_bits_reset(GPIOB, GPIO_PINS_0);
    for (int i = 0; i < 6; i++) {
        spi_i2s_data_transmit(SPI1, send[i]);
        while (spi_i2s_flag_get(SPI1, SPI_I2S_RDBF_FLAG) == RESET) {
        }
        got[i] = (uint8_t)spi_i2s_data_receive(SPI1);
    }
    gpio_bits_set(GPIOB, GPIO_PINS_0);
    num("spi", same(got + 1, send, 5));
    for (int i = 0; i < 6; i++)
        got[i] = 0;
    delay(1);
    dma(DMA1_CHANNEL3, DMA1MUX_CHANNEL3, DMAMUX_DMAREQ_ID_SPI1_RX, (uint32_t)&SPI1->dt, got, 6, false, false);
    dma(DMA1_CHANNEL4, DMA1MUX_CHANNEL4, DMAMUX_DMAREQ_ID_SPI1_TX, (uint32_t)&SPI1->dt, send, 6, true, false);
    gpio_bits_reset(GPIOB, GPIO_PINS_0);
    spi_i2s_dma_receiver_enable(SPI1, TRUE);
    spi_i2s_dma_transmitter_enable(SPI1, TRUE);
    delay(1);
    gpio_bits_set(GPIOB, GPIO_PINS_0);
    num("spi-dma", dma_flag_get(DMA1_FDT3_FLAG) == SET && same(got + 1, send, 5));
}

/* A memory that holds the complement of each place, and at first nobody has written to it. The pins and the timing are
 * those of Artery's example for a clock of 180 MHz, 100 kHz. */
void i2c_lowlevel_init(i2c_handle_type *h) {
    crm_periph_clock_enable(CRM_I2C1_PERIPH_CLOCK, TRUE);
    pin(GPIOB, GPIO_PINS_6 | GPIO_PINS_7, GPIO_MODE_MUX, GPIO_OUTPUT_OPEN_DRAIN, 4);
    nvic_irq_enable(I2C1_EVT_IRQn, 0, 0);
    nvic_irq_enable(I2C1_ERR_IRQn, 0, 0);
    nvic_irq_enable(DMA1_Channel1_IRQn, 0, 0);
    nvic_irq_enable(DMA1_Channel2_IRQn, 0, 0);
    h->dma_tx_channel = DMA1_CHANNEL1;
    h->dma_rx_channel = DMA1_CHANNEL2;
    dma_default_para_init(&h->dma_init_struct);
    h->dma_init_struct.memory_inc_enable = TRUE;
    h->dma_init_struct.peripheral_data_width = DMA_PERIPHERAL_DATA_WIDTH_BYTE;
    h->dma_init_struct.memory_data_width = DMA_MEMORY_DATA_WIDTH_BYTE;
    dma_reset(h->dma_tx_channel);
    dma_reset(h->dma_rx_channel);
    dmamux_init(DMA1MUX_CHANNEL1, DMAMUX_DMAREQ_ID_I2C1_TX);
    dmamux_init(DMA1MUX_CHANNEL2, DMAMUX_DMAREQ_ID_I2C1_RX);
    i2c_init(h->i2cx, 0x0f, 0xf0f03232);
}
static bool holds(const uint8_t *got, uint32_t from, uint32_t n) {
    for (uint32_t i = 0; i < n; i++)
        if (got[i] != (uint8_t) ~(from + i))
            return false;
    return true;
}
static void i2c_works(void) {
    static uint8_t some[5] = {0x11, 0x22, 0x33, 0x44, 0x55}, got[8];
    enum { LONG = 10000000 };
    i2c.i2cx = I2C1;
    i2c_config(&i2c);
    uint32_t good = 0;
    for (uint16_t n = 1; n <= 5; n++)
        good +=
            i2c_memory_read(&i2c, I2C_MEM_ADDR_WIDIH_8, MEMORY, 0x10, got, n, LONG) == I2C_OK && holds(got, 0x10, n);
    num("i2c-reads", good);
    good = 0;
    for (uint16_t n = 1; n <= 5; n++)
        good += i2c_memory_read_int(&i2c, I2C_MEM_ADDR_WIDIH_8, MEMORY, 0x20, got, n, LONG) == I2C_OK &&
                i2c_wait_end(&i2c, LONG) == I2C_OK && holds(got, 0x20, n);
    num("i2c-interrupts", good);
    bool sent = i2c_memory_write_dma(&i2c, I2C_MEM_ADDR_WIDIH_8, MEMORY, 0x40, some, 5, LONG) == I2C_OK &&
                i2c_wait_end(&i2c, LONG) == I2C_OK;
    num("i2c-dma", sent && i2c_memory_read_dma(&i2c, I2C_MEM_ADDR_WIDIH_8, MEMORY, 0x40, got, 5, LONG) == I2C_OK &&
                       i2c_wait_end(&i2c, LONG) == I2C_OK && same(got, some, 5));
    num("i2c-nobody", i2c_master_transmit(&i2c, NOBODY, some, 1, LONG) != I2C_OK && i2c.error_code == I2C_ERR_ACKFAIL);
}

/* Both converters scan a voltage and the reference, over and over; the first one's go to memory. */
static void adc_works(void) {
    static volatile uint16_t scan[4];
    crm_periph_clock_enable(CRM_ADC1_PERIPH_CLOCK, TRUE);
    pin(GPIOA, GPIO_PINS_0, GPIO_MODE_ANALOG, GPIO_OUTPUT_PUSH_PULL, 0);
    adc_common_config_type common;
    adc_common_default_para_init(&common);
    common.div = ADC_HCLK_DIV_6;
    common.tempervintrv_state = TRUE;
    adc_common_config(&common);
    adc_base_config_type base;
    adc_base_default_para_init(&base);
    base.sequence_mode = TRUE;
    base.repeat_mode = TRUE;
    base.data_align = ADC_RIGHT_ALIGNMENT;
    base.ordinary_channel_length = 2;
    adc_base_config(ADC1, &base);
    adc_ordinary_channel_set(ADC1, ADC_CHANNEL_0, 1, ADC_SAMPLETIME_239_5);
    adc_ordinary_channel_set(ADC1, ADC_CHANNEL_17, 2, ADC_SAMPLETIME_239_5);
    adc_dma_mode_enable(ADC1, TRUE);
    dma(DMA1_CHANNEL5, DMA1MUX_CHANNEL5, DMAMUX_DMAREQ_ID_ADC1, (uint32_t)&ADC1->odt, scan, 4, false, true);
    adc_enable(ADC1, TRUE);
    while (adc_flag_get(ADC1, ADC_RDY_FLAG) == RESET) {
    }
    adc_calibration_init(ADC1);
    while (adc_calibration_init_status_get(ADC1)) {
    }
    adc_calibration_start(ADC1);
    while (adc_calibration_status_get(ADC1)) {
    }
    adc_ordinary_software_trigger_enable(ADC1, TRUE);
    delay(1);
    adc_enable(ADC1, FALSE);
    for (int i = 0; i < 4; i++)
        num("scan", scan[i]);
}

/* TMR1 makes 20 kHz in the middle of its period, and TMR3 measures them in cycles of 180 MHz. */
static void timers_work(void) {
    crm_periph_clock_enable(CRM_TMR1_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_TMR3_PERIPH_CLOCK, TRUE);
    pin(GPIOA, GPIO_PINS_8, GPIO_MODE_MUX, GPIO_OUTPUT_PUSH_PULL, 1);
    pin(GPIOA, GPIO_PINS_6, GPIO_MODE_MUX, GPIO_OUTPUT_PUSH_PULL, 2);
    tmr_base_init(TMR1, 4500, 0);
    tmr_cnt_dir_set(TMR1, TMR_COUNT_TWO_WAY_1);
    tmr_output_config_type o;
    tmr_output_default_para_init(&o);
    o.oc_mode = TMR_OUTPUT_CONTROL_PWM_MODE_A;
    o.oc_output_state = TRUE;
    tmr_output_channel_config(TMR1, TMR_SELECT_CHANNEL_1, &o);
    tmr_channel_value_set(TMR1, TMR_SELECT_CHANNEL_1, 1700);
    tmr_output_enable(TMR1, TRUE);
    tmr_counter_enable(TMR1, TRUE);
    tmr_base_init(TMR3, 0xffff, 0);
    tmr_cnt_dir_set(TMR3, TMR_COUNT_UP);
    tmr_input_config_type in;
    tmr_input_default_para_init(&in);
    in.input_channel_select = TMR_SELECT_CHANNEL_1;
    in.input_mapped_select = TMR_CC_CHANNEL_MAPPED_DIRECT;
    in.input_polarity_select = TMR_INPUT_RISING_EDGE;
    tmr_pwm_input_config(TMR3, &in, TMR_CHANNEL_INPUT_DIV_1);
    tmr_trigger_input_select(TMR3, TMR_SUB_INPUT_SEL_C1DF1);
    tmr_sub_mode_select(TMR3, TMR_SUB_RESET_MODE);
    tmr_counter_enable(TMR3, TRUE);
    delay(2);
    num("period", tmr_channel_value_get(TMR3, TMR_SELECT_CHANNEL_1));
    num("high", tmr_channel_value_get(TMR3, TMR_SELECT_CHANNEL_2));
}

/* After Artery's examples communication_mode and filter: 1 Mbit/s of 180 MHz, one frame out of each kind of buffer, and
 * in with what the filter lets in. The other nodes speak 430 ms after the start. */
static void can_works(void) {
    pin(GPIOA, GPIO_PINS_11 | GPIO_PINS_12, GPIO_MODE_MUX, GPIO_OUTPUT_PUSH_PULL, 9);
    crm_periph_clock_enable(CRM_CAN1_PERIPH_CLOCK, TRUE);
    crm_can_clock_select(CRM_CAN1, CRM_CAN_CLOCK_SOURCE_PLL);
    can_software_reset(CAN1, TRUE);
    can_bittime_type bits;
    can_bittime_default_para_init(&bits);
    bits.bittime_div = 1;
    bits.ac_bts1_size = 135;
    bits.ac_bts2_size = 45;
    bits.ac_rsaw_size = 45;
    can_bittime_set(CAN1, &bits);
    can_stb_transmit_mode_set(CAN1, CAN_STB_TRANSMIT_BY_FIFO);
    can_filter_config_type wanted;
    can_filter_default_para_init(&wanted);
    wanted.code_para.id = 0x123;
    wanted.code_para.id_type = CAN_ID_STANDARD;
    wanted.mask_para.id = 0;
    wanted.mask_para.id_type = FALSE;
    wanted.mask_para.data_length = 0xf;
    wanted.mask_para.frame_type = TRUE;
    wanted.mask_para.recv_frame = TRUE;
    can_filter_set(CAN1, CAN_FILTER_NUM_0, &wanted);
    can_software_reset(CAN1, FALSE);
    can_filter_enable(CAN1, CAN_FILTER_NUM_0, TRUE);
    can_retransmission_limit_set(CAN1, CAN_RE_TRANS_TIMES_UNLIMIT);
    can_rearbitration_limit_set(CAN1, CAN_RE_ARBI_TIMES_UNLIMIT);
    can_mode_set(CAN1, CAN_MODE_COMMUNICATE);
    can_txbuf_type t = {0};
    t.id = 0x400;
    t.id_type = CAN_ID_STANDARD;
    t.frame_type = CAN_FRAME_DATA;
    t.data_length = CAN_DLC_BYTES_2;
    t.data[0] = 'A';
    t.data[1] = 'r';
    bool sent =
        can_txbuf_write(CAN1, CAN_TXBUF_PTB, &t) == SUCCESS && can_txbuf_transmit(CAN1, CAN_TRANSMIT_PTB) == SUCCESS;
    while (can_flag_get(CAN1, CAN_TPIF_FLAG) != SET) {
    }
    can_flag_clear(CAN1, CAN_TPIF_FLAG);
    t.id = 0x12345678;
    t.id_type = CAN_ID_EXTENDED;
    t.data[0] = 't';
    sent = sent && can_txbuf_write(CAN1, CAN_TXBUF_STB, &t) == SUCCESS &&
           can_txbuf_transmit(CAN1, CAN_TRANSMIT_STB_ALL) == SUCCESS;
    while (can_flag_get(CAN1, CAN_TSIF_FLAG) != SET) {
    }
    num("can-sends", sent);
    while (ticks < 450) {
    }
    can_rxbuf_type r;
    uint32_t good = 0;
    while (can_rxbuf_status_get(CAN1) != CAN_RXBUF_STATUS_EMPTY && can_rxbuf_read(CAN1, &r) == SUCCESS)
        good = 10 * good + (r.id == 0x123 && r.id_type == CAN_ID_STANDARD && r.data_length == CAN_DLC_BYTES_2 &&
                            r.data[0] == (good ? 'b' : 'a'));
    num("can-hears", good);
    num("can-errors", can_receive_error_counter_get(CAN1) + can_transmit_error_counter_get(CAN1));
    can_reset(CAN1); /* it will sleep, and then the PLL stops */
}

static void flash_works(void) {
    flash_unlock();
    num("flash", flash_sector_erase(SETTINGS) == FLASH_OPERATE_DONE &&
                     flash_word_program(SETTINGS, 0x55667788) == FLASH_OPERATE_DONE &&
                     flash_halfword_program(SETTINGS + 4, 0x3344) == FLASH_OPERATE_DONE &&
                     flash_byte_program(SETTINGS + 6, 0x22) == FLASH_OPERATE_DONE);
    num("again", flash_word_program(SETTINGS, 0x12345678) == FLASH_PROGRAM_ERROR);
    flash_lock();
}

/* As in Artery's example deepsleep_ertc_wakeup: half a second at 35 kHz of LICK, then the clocks anew */
static void sleeps(void) {
    pwc_battery_powered_domain_access(TRUE);
    crm_clock_source_enable(CRM_CLOCK_SOURCE_LICK, TRUE);
    while (crm_flag_get(CRM_LICK_STABLE_FLAG) == RESET) {
    }
    crm_ertc_clock_select(CRM_ERTC_CLOCK_LICK);
    crm_ertc_clock_enable(TRUE);
    ertc_reset();
    ertc_divider_set(124, 279); /* 125 * 280 = 35000 */
    ertc_hour_mode_set(ERTC_HOUR_MODE_24);
    ertc_date_set(26, 12, 31, 4);
    ertc_time_set(23, 59, 59, ERTC_24H);
    exint_init_type e;
    exint_default_para_init(&e);
    e.line_enable = TRUE;
    e.line_mode = EXINT_LINE_INTERRUPT;
    e.line_select = EXINT_LINE_20;
    e.line_polarity = EXINT_TRIGGER_RISING_EDGE;
    exint_init(&e);
    nvic_irq_enable(ERTC_WKUP_IRQn, 0, 0);
    ertc_wakeup_clock_set(ERTC_WAT_CLK_CK_B_16BITS);
    ertc_wakeup_counter_set(1); /* two seconds */
    ertc_flag_clear(ERTC_WATF_FLAG);
    ertc_interrupt_enable(ERTC_WAT_INT, TRUE);
    ertc_wakeup_enable(TRUE);
    SysTick->CTRL = 0;
    pwc_voltage_regulate_set(PWC_REGULATOR_EXTRA_LOW_POWER);
    pwc_deep_sleep_mode_enter(PWC_DEEP_SLEEP_ENTER_WFI);
    system_clock_config();
    beat();
    serial();
    num("woken", wakes);
    ertc_time_type now;
    ertc_calendar_get(&now);
    num("year", now.year);
    num("day", now.month * 100u + now.day);
    num("second", now.hour * 3600u + now.min * 60u + now.sec);
}
void ERTC_WKUP_IRQHandler(void) {
    ertc_flag_clear(ERTC_WATF_FLAG);
    exint_flag_clear(EXINT_LINE_20);
    wakes++;
}

int main(void) {
    system_clock_config();
    beat();
    crm_periph_clock_enable(CRM_GPIOA_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_GPIOB_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_DMA1_PERIPH_CLOCK, TRUE);
    crm_periph_clock_enable(CRM_SCFG_PERIPH_CLOCK, TRUE);
    dmamux_enable(DMA1, TRUE);
    serial();
    bool bitten = crm_flag_get(CRM_WDT_RESET_FLAG) == SET, late = crm_flag_get(CRM_WWDT_RESET_FLAG) == SET;
    crm_flag_clear(CRM_ALL_RESET_FLAG);
    if (!bitten && !late) {
        spi_works();
        i2c_works();
        adc_works();
        timers_work();
        can_works();
        flash_works();
        sleeps();
        /* 40 periods of 32 / 35 kHz; it is fed three times before they are over. */
        wdt_register_write_enable(TRUE);
        wdt_divider_set(WDT_CLK_DIV_32);
        wdt_reload_value_set(39);
        wdt_counter_reload();
        wdt_enable();
        for (int i = 0; i < 3; i++) {
            delay(30);
            wdt_counter_reload();
        }
        out("no more\n");
        for (;;) {
        }
    }
    num("kept", *(volatile uint32_t *)SETTINGS == 0x55667788 && *(volatile uint32_t *)(SETTINGS + 4) == 0xff223344);
    if (late) {
        out("done\n");
        for (;;) {
        }
    }
    crm_periph_clock_enable(CRM_WWDT_PERIPH_CLOCK, TRUE);
    wwdt_divider_set(WWDT_PCLK1_DIV_32768);
    wwdt_window_counter_set(0x7f);
    uint32_t began = ticks;
    wwdt_enable(0x7f);
    wwdt_interrupt_enable();
    nvic_irq_enable(WWDT_IRQn, 0, 0);
    while (!wakes) {
    }
    began = ticks - began;
    wwdt_counter_set(0x7f); /* or it bites before this line is out */
    num("window", began);
    for (;;) {
    }
}
