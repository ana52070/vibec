/* 演示用的极简外设库：GPIO 配置 */
#include "stm32f10x.h"

void GPIO_InitPin(GPIO_TypeDef *port, uint8_t pin, uint8_t mode)
{
    volatile uint32_t *cr = pin < 8 ? &port->CRL : &port->CRH;
    uint8_t shift = (pin % 8) * 4;
    *cr = (*cr & ~(0xFu << shift)) | ((uint32_t)(mode & 0xF) << shift);
    if (mode == GPIO_MODE_IN_PU) port->ODR |= 1u << pin;
}
