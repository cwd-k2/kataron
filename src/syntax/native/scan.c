/* Shared lexical grammar. Perl decides whether a keyword is live in XS.
 * Tree-sitter confirms the same candidate anchors in the static frontend.
 * Only delimiters and ranges belong here, never judgments about types. */
#include "cursor.h"

int kt_variant(const char *src, size_t size, size_t *next, kt_part *out) {
    if (*next >= size) return 0;
    Cursor c = {src, size, *next, NULL, 0, 0};
    skip(&c);
    out->start = c.i;
    ident(&c);
    out->key = c.i;
    if (out->start == c.i) return 0;
    skip(&c);
    out->kind = peek(&c) == '(';
    if (out->kind && group(&c, '(', ")") <= 0) return 0;
    out->end = out->kind ? c.i : out->key;
    skip(&c);
    if (c.i != c.n) {
        if (!take(&c, '|')) return 0;
        skip(&c);
        if (c.i == c.n) return 0;
    }
    *next = c.i;
    return 1;
}

static int annotation(Cursor *c, size_t key, const char *stops, int arg) {
    skip(c);
    size_t start = c->i;
    if (c->i == c->n && !arg) return KT_MORE;
    if (starts(c, "::") || !take(c, ':')) {
        if (arg) part(c, '_', start, key);
        return 1;
    }
    TRY(until(c, stops, 1));
    size_t a = start+1, b = c->i;
    while (a < b && space(c->s[a])) a++;
    while (b > a && space(c->s[b-1])) b--;
#define ATTR(x) (b-a == sizeof(x)-1 && !memcmp(c->s+a, x, sizeof(x)-1))
    if (ATTR("shared") || ATTR("unique") || ATTR("lvalue") || ATTR("method"))
        return KT_DECLINE;
#undef ATTR
    part(c, arg ? ':' : 'v', start, key);
    return 1;
}
static int binding(Cursor *c, int sub) {
    skip(c);
    if (sub) {
        ident(c);
        skip(c);
        while (starts(c, "::")) { c->i += 2; ident(c); skip(c); }
        if (peek(c) == '<') TRY(group(c, '<', ">"));
        skip(c);
        if (peek(c) == '[') TRY(group(c, '[', "]"));
    }
    if (take(c, '(')) {
        while (!take(c, ')')) {
            size_t key = c->i;
            if (take(c, '$') || take(c, '@') || take(c, '%')) ident(c);
            else if (starts(c, "undef")) c->i += 5;
            else return missing(c);
            TRY(annotation(c, key, "=,)", 1));
            if (take(c, '=')) TRY(until(c, ",)", 0));
            if (!take(c, ',')) {
                if (!take(c, ')')) return missing(c);
                break;
            }
        }
        if (sub) {
            skip(c);
            size_t start = c->i;
            if (take(c, ':') || starts(c, "where")) {
                TRY(until(c, "{;", 1));
                part(c, 'r', start, 0);
            } else if (c->i == c->n) return KT_MORE;
        } else TRY(annotation(c, (size_t)-1, "=;}", 0));
    } else if (!sub) {
        size_t key = c->i;
        if (!(take(c, '$') || take(c, '@') || take(c, '%'))) return missing(c);
        ident(c);
        TRY(annotation(c, key, "=;}", 0));
    } else if (c->i == c->n) return KT_MORE;
    return 1;
}

int kt_scan(const char *word, size_t len, const char *src, size_t size,
            kt_part *out, size_t capacity, size_t *end) {
    Cursor cursor = {src, size, 0, out, capacity, 0}, *c = &cursor;
#define WORD(x) (len == sizeof(x)-1 && !memcmp(word, x, len))
    if (WORD("sub") || WORD("my")) {
        TRY(binding(c, WORD("sub")));
    } else if (WORD("validate") || WORD("resolve")) {
        TRY(group(c, '<', ">"));
        skip(c);
        if (peek(c) != '(') return missing(c);
    } else if (WORD("where")) {
        skip(c);
        if (peek(c) == '<') TRY(group(c, '<', ">"));
        TRY(group(c, '(', ")"));
        if (!take(c, '{')) return missing(c);
        part(c, 'w', 0, 0);
        TRY(until(c, "}", 0));
        part(c, '}', c->i, 0);
    } else if (WORD("data") || WORD("def") || WORD("impl")) {
        skip(c);
        size_t start = c->i;
        if (starts(c, "=>") || peek(c) == '(') return KT_DECLINE;
        TRY(until(c, ";}", 0));
        const char *eq = memchr(src+start, '=', c->i-start);
        if (!eq) return KT_DECLINE;
        part(c, 'd', start, (size_t)(eq-src));
    } else return KT_DECLINE;
#undef WORD
    *end = c->i;
    if (c->count > capacity) return KT_GROW;
    for (size_t i = 0; i < c->count; i++)
        if (out[i].kind != '_') return (int)c->count;
    return KT_DECLINE;
}
