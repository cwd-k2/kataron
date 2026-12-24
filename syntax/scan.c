/* Shared lexical grammar. Perl decides whether a keyword is live in XS.
 * Tree-sitter confirms the same candidate anchors in the static frontend.
 * Only delimiters and ranges belong here, never judgments about types. */
#include "scan.h"
#include <string.h>

typedef struct {
    const char *s;
    size_t n, i;
    kt_part *out;
    size_t cap, count;
} Cursor;

static char peek(Cursor *c) { return c->i < c->n ? c->s[c->i] : 0; }
static int space(char b) { return b && strchr(" \t\r\n\f\v", b); }
static void skip(Cursor *c) {
    for (;;) {
        while (space(peek(c))) c->i++;
        if (peek(c) != '#') return;
        while (c->i < c->n && c->s[c->i] != '\n') c->i++;
    }
}
static int starts(Cursor *c, const char *s) {
    size_t n = strlen(s);
    return n <= c->n - c->i && !memcmp(c->s + c->i, s, n);
}
static int take(Cursor *c, char b) {
    skip(c);
    if (peek(c) != b) return 0;
    c->i++;
    return 1;
}
static void ident(Cursor *c) {
    char b;
    while ((b = peek(c)) == '_' || (b >= 'a' && b <= 'z') ||
           (b >= 'A' && b <= 'Z') || (b >= '0' && b <= '9')) c->i++;
}
static void part(Cursor *c, char kind, size_t start, size_t key) {
    if (c->count < c->cap) {
        kt_part *p = c->out + c->count;
        p->kind = kind; p->start = start; p->end = c->i; p->key = key;
    }
    c->count++;
}
#define TRY(call) do { int rc = (call); if (rc <= 0) return rc; } while (0)
static int missing(Cursor *c) { return c->i == c->n ? KT_MORE : KT_DECLINE; }

/* Angle brackets in Perl expressions (defaults and predicates) are
 * comparisons. At a return boundary +{ starts a record, { starts a body. */
static int until(Cursor *c, const char *stops, int angles) {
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

static int group(Cursor *c, char open, const char *stop) {
    if (!take(c, open)) return missing(c);
    size_t start = c->i - 1;
    TRY(until(c, stop, 1));
    c->i++;
    part(c, open, start, 0);
    return 1;
}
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
