/* hal_mcu.h - the handles of hal.h for the STM32G4, and what is special here.
 *
 * Clock: 170 MHz from the internal oscillator, which is 1 % off at 0 to 85 C, and up to 2 % at the
 * ends of the range. hal_millis() and all delays, baud rates and frequencies are as good as that.
 *
 * Time: goes on in steps of an interrupt per millisecond, so hal_idle() returns after one at the
 * latest. Interrupts that are off, or a callback of hal_motor.h that runs, for longer than
 * a millisecond make the clock lose time.
 *
 * PWM: changes take effect when the running period ends, without a broken pulse in between. The
 * inactive level is low, also for complementary outputs. From 1 Hz to 85 MHz.
 *
 * ADC: 12 bits. The pin is connected for 1.1 us, for which it needs a source below some 10 kOhm, or
 * a capacitor beside it. hal_adc_read() is for main(), not for callbacks.
 *
 * Motor (hal_motor.h): TIM1, on some chips also TIM8, u v w on its channels 1, 2 and 3. Two inputs are
 * sampled at a time, so u and v need one that ADC1 reaches and one that ADC2 reaches, and of three
 * currents w is sampled 0.6 us later. A current is connected for 0.29 us, an input for 1.1 us; a
 * period must be twice as long as all of that takes. 1300 Hz and more; the dead time is 5.9 us at the
 * most, in steps of 5.9 ns that grow with it. The trip input has no resistor inside. A callback
 * that takes longer than a millisecond makes `missed` too small.
 *
 * Encoder (hal_encoder.h): two pins on channels 1 and 2 of a timer. Edges closer together than 47 ns
 * are taken for noise. 65536 counts in a turn at the most, 4294967295 with TIM2.
 *
 * Beat (hal_timer.h): TIM7, which nothing else uses. 1 Hz to 340 kHz.
 */
#ifndef HAL_MCU_H
#define HAL_MCU_H

#include <stdint.h>

#include "af_g4.h"

#define HAL_HAS_MOTOR
#define HAL_HAS_ENCODER
#define HAL_HAS_TIMER

/* The port, 0 for A, times 16 plus the number of the pin. Which of them a chip has depends on its
 * package. */
typedef uint8_t hal_pin;
enum {
    HAL_PA0 = 0x00,
    HAL_PA1,
    HAL_PA2,
    HAL_PA3,
    HAL_PA4,
    HAL_PA5,
    HAL_PA6,
    HAL_PA7,
    HAL_PA8,
    HAL_PA9,
    HAL_PA10,
    HAL_PA11,
    HAL_PA12,
    HAL_PA13,
    HAL_PA14,
    HAL_PA15,
    HAL_PB0 = 0x10,
    HAL_PB1,
    HAL_PB2,
    HAL_PB3,
    HAL_PB4,
    HAL_PB5,
    HAL_PB6,
    HAL_PB7,
    HAL_PB8,
    HAL_PB9,
    HAL_PB10,
    HAL_PB11,
    HAL_PB12,
    HAL_PB13,
    HAL_PB14,
    HAL_PB15,
    HAL_PC0 = 0x20,
    HAL_PC1,
    HAL_PC2,
    HAL_PC3,
    HAL_PC4,
    HAL_PC5,
    HAL_PC6,
    HAL_PC7,
    HAL_PC8,
    HAL_PC9,
    HAL_PC10,
    HAL_PC11,
    HAL_PC12,
    HAL_PC13,
    HAL_PC14,
    HAL_PC15,
    HAL_PD0 = 0x30,
    HAL_PD1,
    HAL_PD2,
    HAL_PD3,
    HAL_PD4,
    HAL_PD5,
    HAL_PD6,
    HAL_PD7,
    HAL_PD8,
    HAL_PD9,
    HAL_PD10,
    HAL_PD11,
    HAL_PD12,
    HAL_PD13,
    HAL_PD14,
    HAL_PD15,
    HAL_PE0 = 0x40,
    HAL_PE1,
    HAL_PE2,
    HAL_PE3,
    HAL_PE4,
    HAL_PE5,
    HAL_PE6,
    HAL_PE7,
    HAL_PE8,
    HAL_PE9,
    HAL_PE10,
    HAL_PE11,
    HAL_PE12,
    HAL_PE13,
    HAL_PE14,
    HAL_PE15,
    HAL_PF0 = 0x50,
    HAL_PF1,
    HAL_PF2,
    HAL_PF3,
    HAL_PF4,
    HAL_PF5,
    HAL_PF6,
    HAL_PF7,
    HAL_PF8,
    HAL_PF9,
    HAL_PF10,
    HAL_PF11,
    HAL_PF12,
    HAL_PF13,
    HAL_PF14,
    HAL_PF15,
    HAL_PG0 = 0x60,
    HAL_PG1,
    HAL_PG2,
    HAL_PG3,
    HAL_PG4,
    HAL_PG5,
    HAL_PG6,
    HAL_PG7,
    HAL_PG8,
    HAL_PG9,
    HAL_PG10,
    HAL_NO_PIN = 0xff,
};
enum { HAL_TIM1, HAL_TIM8, HAL_TIM2, HAL_TIM3, HAL_TIM4, HAL_TIM15, HAL_TIM16, HAL_TIM17, HAL_TIM7 };

typedef struct {
    hal_pin pin;
    uint8_t timer, channel, complementary, function;
} hal_pwm;
typedef struct {
    hal_pin pin;
    uint8_t channel;
} hal_adc;
typedef struct {
    hal_pin pin[6]; /* uh ul vh vl wh wl */
    uint8_t function[6];
    uint8_t timer;
} hal_motor;
typedef struct {
    hal_pin a, b;
    uint8_t function_a, function_b, timer;
} hal_encoder;

/* The names of timers and pins go in as they are written, before anything could replace them. */
#define HAL_PIN(pin) ((hal_pin)HAL_##pin)
#define HAL_PICK_0(straight, complementary) straight
#define HAL_PICK_1(straight, complementary) complementary
#define HAL_PWM(pin, timer, channel, complementary)                                                                    \
    ((hal_pwm){HAL_##pin, HAL_##timer, channel, complementary,                                                         \
               HAL_PICK_##complementary(HAL_AF_##timer##_CH##channel##_##pin, HAL_AF_##timer##_CH##channel##N_##pin)})
#define HAL_ADC(pin, channel) ((hal_adc){HAL_##pin, channel})
#define HAL_BRIDGE(uh, ul, vh, vl, wh, wl, timer)                                                                      \
    ((hal_motor){                                                                                                      \
        {HAL_##uh, HAL_##ul, HAL_##vh, HAL_##vl, HAL_##wh, HAL_##wl},                                                  \
        {HAL_AF_##timer##_CH1_##uh, HAL_AF_##timer##_CH1N_##ul, HAL_AF_##timer##_CH2_##vh, HAL_AF_##timer##_CH2N_##vl, \
         HAL_AF_##timer##_CH3_##wh, HAL_AF_##timer##_CH3N_##wl},                                                       \
        HAL_##timer,                                                                                                   \
    })
#define HAL_ENCODER(a, b, timer)                                                                                       \
    ((hal_encoder){HAL_##a, HAL_##b, HAL_AF_##timer##_CH1_##a, HAL_AF_##timer##_CH2_##b, HAL_##timer})

#include "hal_comms.h"

#endif
