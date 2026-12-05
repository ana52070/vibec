/* 演示用的极简 STM32F10x 寄存器定义（节选、自写），用于补全与跳转演示。 */
#ifndef STM32F10X_H
#define STM32F10X_H
#include <stdint.h>
typedef struct { volatile uint32_t CRL, CRH, IDR, ODR, BSRR, BRR, LCKR; } GPIO_TypeDef;
typedef struct { volatile uint32_t SR, DR, BRR, CR1, CR2, CR3, GTPR; } USART_TypeDef;
typedef struct { volatile uint32_t SR, CR1, CR2, SMPR1, SMPR2, JOFR[4], HTR, LTR, SQR1, SQR2, SQR3, JSQR, JDR[4], DR; } ADC_TypeDef;
typedef struct { volatile uint32_t CR, CFGR, CIR, APB2RSTR, APB1RSTR, AHBENR, APB2ENR, APB1ENR, BDCR, CSR; } RCC_TypeDef;
typedef enum { USART1_IRQn = 37, USART2_IRQn = 38, USART3_IRQn = 39 } IRQn_Type;

#define PERIPH_BASE     0x40000000u
#define APB2PERIPH_BASE (PERIPH_BASE + 0x10000u)
#define GPIOA_BASE      (APB2PERIPH_BASE + 0x0800u)
#define GPIOB_BASE      (APB2PERIPH_BASE + 0x0C00u)
#define GPIOC_BASE      (APB2PERIPH_BASE + 0x1000u)
#define ADC1_BASE       (APB2PERIPH_BASE + 0x2400u)
#define USART1_BASE     (APB2PERIPH_BASE + 0x3800u)
#define USART2_BASE     (PERIPH_BASE + 0x4400u)
#define USART3_BASE     (PERIPH_BASE + 0x4800u)
#define RCC_BASE        (PERIPH_BASE + 0x21000u)

#define GPIOA   ((GPIO_TypeDef *)GPIOA_BASE)
#define GPIOB   ((GPIO_TypeDef *)GPIOB_BASE)
#define GPIOC   ((GPIO_TypeDef *)GPIOC_BASE)
#define ADC1    ((ADC_TypeDef *)ADC1_BASE)
#define USART1  ((USART_TypeDef *)USART1_BASE)
#define USART2  ((USART_TypeDef *)USART2_BASE)
#define USART3  ((USART_TypeDef *)USART3_BASE)
#define RCC     ((RCC_TypeDef *)RCC_BASE)

#define RCC_APB2ENR_IOPAEN   (1u << 2)
#define RCC_APB2ENR_IOPBEN   (1u << 3)
#define RCC_APB2ENR_IOPCEN   (1u << 4)
#define RCC_APB2ENR_ADC1EN   (1u << 9)
#define RCC_APB2ENR_USART1EN (1u << 14)
#define USART_SR_RXNE    (1u << 5)
#define USART_SR_TXE     (1u << 7)
#define USART_CR1_RE     (1u << 2)
#define USART_CR1_TE     (1u << 3)
#define USART_CR1_RXNEIE (1u << 5)
#define USART_CR1_UE     (1u << 13)
#define ADC_SR_EOC       (1u << 1)
#define ADC_CR2_ADON     (1u << 0)
#define ADC_CR2_TSVREFE  (1u << 23)

#define GPIO_MODE_IN_FLOATING 0x4
#define GPIO_MODE_IN_PU       0x8
#define GPIO_MODE_OUT_PP      0x3
#define GPIO_MODE_AF_PP       0xB

void GPIO_InitPin(GPIO_TypeDef *port, uint8_t pin, uint8_t mode);
void NVIC_SetPriorityGrouping(uint32_t group);
void NVIC_EnableIRQ(IRQn_Type irq);
void SystemInit(void);
#endif
