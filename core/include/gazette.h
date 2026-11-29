#ifndef GAZETTE_H
#define GAZETTE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct GzCore GzCore;

GzCore *gz_open(const char *data_dir);
void gz_close(GzCore *core);
void gz_string_free(char *s);
char *gz_fetch_plan(GzCore *core, int64_t now, bool force);
char *gz_ingest(GzCore *core, const char *response_json, const uint8_t *body, size_t len, int64_t now);
char *gz_feed(GzCore *core, const char *query_json, int64_t now);
char *gz_event(GzCore *core, const char *event_json, int64_t now);
char *gz_config(GzCore *core);
char *gz_set_config(GzCore *core, const char *config_json);

#endif
