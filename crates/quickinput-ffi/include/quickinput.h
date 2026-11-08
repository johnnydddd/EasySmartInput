#ifndef QUICKINPUT_H
#define QUICKINPUT_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct QiEngine QiEngine;
typedef struct { unsigned char *data; size_t len; } QiBuffer;
/* UTF-8 paths; error_out must initially be {NULL, 0}. One thread per engine. */
QiEngine *qi_engine_create(const char *resource_dir, const char *user_data_dir, QiBuffer *error_out);
/* Version 1 JSON, borrowed for this call; maximum request size 65536 bytes. */
QiBuffer qi_engine_handle_event(QiEngine *engine, const unsigned char *json, size_t len);
/* Each returned buffer and handle must be released exactly once. NULL is safe. */
void qi_buffer_free(QiBuffer buffer);
void qi_engine_destroy(QiEngine *engine);
#ifdef __cplusplus
}
#endif
#endif
