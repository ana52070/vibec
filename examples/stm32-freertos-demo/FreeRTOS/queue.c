/* 极简替身：环形队列（不处理阻塞，仅供演示） */
#include <string.h>
#include "queue.h"
typedef struct { uint8_t buf[256]; UBaseType_t item, len, head, count; } Q;
static Q pool[4];
static int used;

QueueHandle_t xQueueCreate(UBaseType_t len, UBaseType_t item)
{
    Q *q = &pool[used++];
    q->item = item;
    q->len = len;
    q->head = q->count = 0;
    return q;
}

BaseType_t xQueueSend(QueueHandle_t h, const void *item, TickType_t wait)
{
    Q *q = h;
    (void)wait;
    if (q->count == q->len) return pdFALSE;
    memcpy(&q->buf[((q->head + q->count) % q->len) * q->item], item, q->item);
    q->count++;
    return pdTRUE;
}

BaseType_t xQueueSendFromISR(QueueHandle_t h, const void *item, BaseType_t *woken)
{
    *woken = pdFALSE;
    return xQueueSend(h, item, 0);
}

BaseType_t xQueueReceive(QueueHandle_t h, void *item, TickType_t wait)
{
    Q *q = h;
    (void)wait;
    if (!q->count) return pdFALSE;
    memcpy(item, &q->buf[q->head * q->item], q->item);
    q->head = (q->head + 1) % q->len;
    q->count--;
    return pdTRUE;
}
