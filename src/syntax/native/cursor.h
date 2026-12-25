#ifndef KATARON_CURSOR_H
#define KATARON_CURSOR_H
#include "scan.h"
#include <string.h>

typedef struct {
    const char *s;
    size_t n, i;
    kt_part *out;
    size_t cap, count;
} Cursor;

static inline char peek(Cursor *c) { return c->i < c->n ? c->s[c->i] : 0; }
static inline int space(char b) { return b && strchr(" \t\r\n\f\v", b); }
static inline void skip(Cursor *c) {
    for (;;) {
        while (space(peek(c))) c->i++;
        if (peek(c) != '#') return;
        while (c->i < c->n && c->s[c->i] != '\n') c->i++;
    }
}
static inline int starts(Cursor *c, const char *s) {
    size_t n = strlen(s);
    return n <= c->n - c->i && !memcmp(c->s + c->i, s, n);
}
static inline int take(Cursor *c, char b) {
    skip(c);
    if (peek(c) != b) return 0;
    c->i++;
    return 1;
}
static inline void ident(Cursor *c) {
    char b;
    while ((b = peek(c)) == '_' || (b >= 'a' && b <= 'z') ||
           (b >= 'A' && b <= 'Z') || (b >= '0' && b <= '9')) c->i++;
}
static inline void part(Cursor *c, char kind, size_t start, size_t key) {
    if (c->count < c->cap) {
        kt_part *p = c->out + c->count;
        p->kind = kind; p->start = start; p->end = c->i; p->key = key;
    }
    c->count++;
}
#define TRY(call) do { int rc = (call); if (rc <= 0) return rc; } while (0)
static inline int missing(Cursor *c) { return c->i == c->n ? KT_MORE : KT_DECLINE; }

/* Angle brackets in Perl expressions (defaults and predicates) are
 * comparisons. At a return boundary +{ starts a record, { starts a body. */
static inline int until(Cursor *c, const char *stops, int angles) {
    char stack[512], prev = 0;
    unsigned depth = 0, braces = 0;
    int premise = 0, variable = 0;
    while (c->i < c->n) {
        char b = peek(c), close = 0;
        if (!depth && b && strchr(stops, b) && !(b == '{' && prev == '+')) return 1;
        if (b == '#') { skip(c); continue; }
        if (b == ';' && !braces && strcmp(stops, "}")) return KT_DECLINE;
        if (starts(c, "->")) { c->i += 2; prev = '>'; continue; }
        if (b == 'w' && starts(c, "where")) premise = 1;
        if (b == '$') variable = 1;
        c->i++;
        if (!space(b)) prev = b;
        if (b == '\'' || b == '"') {
            for (;;) {
                if (c->i == c->n) return KT_MORE;
                char q = c->s[c->i++];
                if (q == b) break;
                if (q == '\\') {
                    if (c->i == c->n) return KT_MORE;
                    c->i++;
                }
            }
        } else if (b == '(') close = ')';
        else if (b == '[') close = ']';
        else if (b == '{') { close = '}'; braces++; }
        else if (b == '<' && angles && !braces && peek(c) != '=' &&
                 !(premise && variable && !strcmp(stops, "{;"))) close = '>';
        else if (depth && stack[depth-1] == b) {
            depth--;
            if (b == '}') braces--;
        } else if (b == ')' || b == ']' || b == '}') return KT_DECLINE;
        if (close) {
            if (depth == sizeof stack) return KT_DECLINE;
            stack[depth++] = close;
        }
    }
    return KT_MORE;
}

static inline int group(Cursor *c, char open, const char *stop) {
    if (!take(c, open)) return missing(c);
    size_t start = c->i - 1;
    TRY(until(c, stop, 1));
    c->i++;
    part(c, open, start, 0);
    return 1;
}
#endif
