/* 极简替身：双向链表 */
#include "FreeRTOS.h"
typedef struct Item { struct Item *next, *prev; void *owner; } ListItem_t;

void vListInsertEnd(ListItem_t *head, ListItem_t *item)
{
    item->next = head;
    item->prev = head->prev;
    head->prev->next = item;
    head->prev = item;
}

void vListRemove(ListItem_t *item)
{
    item->prev->next = item->next;
    item->next->prev = item->prev;
}
