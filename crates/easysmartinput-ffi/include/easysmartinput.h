#ifndef EASYSMARTINPUT_H
#define EASYSMARTINPUT_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct EsiEngine EsiEngine;
typedef struct { unsigned char *data; size_t len; } EsiBuffer;
/* UTF-8 paths; error_out must initially be {NULL, 0}. One thread per engine. */
EsiEngine *esi_engine_create(const char *resource_dir, const char *user_data_dir, EsiBuffer *error_out);
/* Version 1 JSON, borrowed for this call; maximum request size 65536 bytes. */
EsiBuffer esi_engine_handle_event(EsiEngine *engine, const unsigned char *json, size_t len);
/* Each returned buffer and handle must be released exactly once. NULL is safe. */
void esi_buffer_free(EsiBuffer buffer);
void esi_engine_destroy(EsiEngine *engine);
#ifdef __cplusplus
}
#endif
#endif
