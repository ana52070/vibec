#ifndef USART_H
#define USART_H
#include <stdint.h>
void USART1_Init(uint32_t baud);
void USART1_SendByte(uint8_t b);
void USART1_Printf(const char *fmt, ...);
#endif
