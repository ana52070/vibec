#include <stdarg.h>
#include <stdio.h>
#include "stm32f10x.h"
#include "FreeRTOS.h"
#include "queue.h"
#include "app.h"
#include "usart.h"

/* USART1：PA9 发、PA10 收，开接收中断，中断优先级分组 4 */
void USART1_Init(uint32_t baud)
{
    RCC->APB2ENR |= RCC_APB2ENR_USART1EN | RCC_APB2ENR_IOPAEN;
    GPIO_InitPin(GPIOA, 9, GPIO_MODE_AF_PP);
    GPIO_InitPin(GPIOA, 10, GPIO_MODE_IN_FLOATING);
    USART1->BRR = 72000000u / baud;
    USART1->CR1 = USART_CR1_UE | USART_CR1_TE | USART_CR1_RE | USART_CR1_RXNEIE;
    NVIC_SetPriorityGrouping(4);
    NVIC_EnableIRQ(USART1_IRQn);
}

void USART1_SendByte(uint8_t b)
{
    while (!(USART1->SR & USART_SR_TXE)) { }
    USART1->DR = b;
}

void USART1_Printf(const char *fmt, ...)
{
    char buf[64];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(buf, sizeof buf, fmt, ap);
    va_end(ap);
    for (int i = 0; i < n && i < (int)sizeof buf; i++) USART1_SendByte((uint8_t)buf[i]);
}

/* 收到一个字节就丢进 rxQueue，交给 uart_task 拼行 */
void USART1_IRQHandler(void)
{
    BaseType_t woken = pdFALSE;
    if (USART1->SR & USART_SR_RXNE) {
        uint8_t b = (uint8_t)USART1->DR;
        xQueueSendFromISR(rxQueue, &b, &woken);
    }
    portYIELD_FROM_ISR(woken);
}
