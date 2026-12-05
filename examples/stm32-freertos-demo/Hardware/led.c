#include "stm32f10x.h"
#include "led.h"

/* 运行灯 PC13、报警灯 PB5，推挽输出，低电平点亮 */
void LED_Init(void)
{
    RCC->APB2ENR |= RCC_APB2ENR_IOPBEN | RCC_APB2ENR_IOPCEN;
    GPIO_InitPin(GPIOC, 13, GPIO_MODE_OUT_PP);
    GPIO_InitPin(GPIOB, 5, GPIO_MODE_OUT_PP);
    LED_Set(LED_RUN, 0);
    LED_Set(LED_ALARM, 0);
}

void LED_Set(int which, int on)
{
    GPIO_TypeDef *port = which == LED_RUN ? GPIOC : GPIOB;
    uint16_t pin = which == LED_RUN ? (1u << 13) : (1u << 5);
    if (on) port->BRR = pin; else port->BSRR = pin;
}

void LED_Toggle(int which)
{
    GPIO_TypeDef *port = which == LED_RUN ? GPIOC : GPIOB;
    uint16_t pin = which == LED_RUN ? (1u << 13) : (1u << 5);
    port->ODR ^= pin;
}
