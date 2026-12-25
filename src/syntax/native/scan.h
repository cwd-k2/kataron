/* Byte offsets relative to the first byte AFTER the keyword. The caller
 * owns both buffers. No text, type, or Perl objects are retained. */
#ifndef KATARON_SCAN_H
#define KATARON_SCAN_H
#include <stddef.h>
/* kind uses the opening delimiter for groups, ':'/'_' for parameters,
 * 'v' for storage, 'r' for the return/where tail, 'd' for declarations,
 * and 'w'/'}' for a where block. key locates the bound variable (SIZE_MAX
 * for the whole binding) or the '=' separating a declaration's sides. */
typedef struct {
    size_t kind, start, end, key;
} kt_part;
enum { KT_MORE = -1, KT_GROW = -2, KT_DECLINE = 0 };
int kt_scan(const char *word, size_t len, const char *src, size_t size,
            kt_part *out, size_t capacity, size_t *end);
/* One constructor, with the end of its name in key, and kind = 1 for
 * a payload. next advances past a separator or to the end of the list. */
int kt_variant(const char *src, size_t size, size_t *next, kt_part *out);
#endif
