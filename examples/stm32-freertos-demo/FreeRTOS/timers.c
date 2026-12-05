/* 极简替身：软件定时器服务任务 */
#include "task.h"

static void prvTimerTask(void *arg)
{
    (void)arg;
    for (;;) {
        vTaskDelay(portMAX_DELAY);
    }
}

void xTimerCreateTimerTask(void)
{
    xTaskCreate(prvTimerTask, "Tmr Svc", 128, NULL, 4, NULL);
}
