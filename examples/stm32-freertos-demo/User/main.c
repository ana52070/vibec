/* 温湿度小板：上电初始化外设，建 4 个任务后交给 FreeRTOS 调度 */
#include "FreeRTOS.h"
#include "task.h"
#include "queue.h"
#include "app.h"
#include "led.h"
#include "key.h"
#include "adc.h"
#include "usart.h"

QueueHandle_t keyQueue;      /* 按键事件：key_task -> uart_task */
QueueHandle_t rxQueue;       /* 串口收到的字节：USART1_IRQHandler -> uart_task */
volatile uint16_t g_temperature_x10;  /* 最新温度 ×10，sensor_task 写，uart_task 读 */
volatile uint8_t  g_alarm;            /* 超温报警标志 */

int main(void)
{
    SystemInit();
    LED_Init();
    Key_Init();
    ADC1_Init();
    USART1_Init(115200);

    keyQueue = xQueueCreate(8, sizeof(uint8_t));
    rxQueue  = xQueueCreate(64, sizeof(uint8_t));

    xTaskCreate(led_task,    "led",    128, NULL, 1, NULL);
    xTaskCreate(key_task,    "key",    128, NULL, 2, NULL);
    xTaskCreate(sensor_task, "sensor", 256, NULL, 2, NULL);
    xTaskCreate(uart_task,   "uart",   256, NULL, 3, NULL);

    vTaskStartScheduler();
    while (1) { }
}

/* 心跳灯：正常 500 ms 翻转一次，报警时 100 ms 快闪 */
void led_task(void *arg)
{
    (void)arg;
    while (1) {
        LED_Toggle(LED_RUN);
        vTaskDelay(g_alarm ? 100 : 500);
    }
}

/* 每 10 ms 扫一次按键，连续两次读到同一个键才算按下 */
void key_task(void *arg)
{
    uint8_t last = KEY_NONE, now;
    (void)arg;
    while (1) {
        now = Key_Scan();
        if (now != KEY_NONE && now == last) {
            xQueueSend(keyQueue, &now, 0);
            while (Key_Scan() == now) vTaskDelay(10);   /* 等松手 */
            now = KEY_NONE;
        }
        last = now;
        vTaskDelay(10);
    }
}

/* 每 500 ms 采一次温度，做 8 点滑动平均，超过 45.0 ℃ 置报警 */
void sensor_task(void *arg)
{
    uint16_t buf[8] = {0};
    uint8_t i = 0, n = 0;
    uint32_t sum;
    (void)arg;
    while (1) {
        buf[i] = ADC1_ReadTemperatureX10();
        i = (i + 1) % 8;
        if (n < 8) n++;
        sum = 0;
        for (uint8_t k = 0; k < n; k++) sum += buf[k];
        g_temperature_x10 = (uint16_t)(sum / n);
        g_alarm = g_temperature_x10 > 450;
        vTaskDelay(500);
    }
}

/* 串口命令：收到一行 "T?" 回报温度；按键 1 主动上报一次 */
void uart_task(void *arg)
{
    char line[32];
    uint8_t len = 0, ch, key;
    (void)arg;
    while (1) {
        if (xQueueReceive(keyQueue, &key, 0) == pdTRUE && key == KEY_1) {
            USART1_Printf("temp=%d.%d\r\n", g_temperature_x10 / 10, g_temperature_x10 % 10);
        }
        if (xQueueReceive(rxQueue, &ch, 20) != pdTRUE) continue;
        if (ch == '\n' || len == sizeof(line) - 1) {
            line[len] = 0;
            if (line[0] == 'T' && line[1] == '?') {
                USART1_Printf("temp=%d.%d alarm=%d\r\n", g_temperature_x10 / 10, g_temperature_x10 % 10, g_alarm);
            }
            len = 0;
        } else if (ch != '\r') {
            line[len++] = (char)ch;
        }
    }
}
