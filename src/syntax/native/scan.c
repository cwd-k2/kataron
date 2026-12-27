/* Shared lexical grammar. Perl decides whether a keyword is live in XS.
 * Tree-sitter confirms the same candidate anchors in the static frontend.
 * Only delimiters and ranges belong here, never judgments about types. */
#include "cursor.h"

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
    if (WORD("field")) {
        skip(c);
        size_t key=c->i;
        if (!take(c,'$')) return missing(c);
        ident(c);
        skip(c);
        size_t start=c->i;
        if (!take(c,':') || peek(c)==':') return KT_DECLINE;
        skip(c);
        /* Native lowercase attributes such as :param belong to Perl.
         * A type annotation ends at the first attribute or initializer. */
        if (starts(c,"param") || starts(c,"reader") || starts(c,"writer"))
            return KT_DECLINE;
        TRY(until(c,":=;}",1));
        while (starts(c,"::")) {
            c->i+=2;
            TRY(until(c,":=;}",1));
        }
        part(c,'v',start,key);
    } else if (WORD("sub") || WORD("method") || WORD("my")) {
        TRY(binding(c, !WORD("my")));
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
    } else if (WORD("def") || WORD("impl")) {
        skip(c);
        size_t start = c->i;
        if (starts(c, "=>") || peek(c) == '(') return KT_DECLINE;
        /* A package contract has no value-level body. Its closing brace
         * terminates the declaration even without a semicolon. */
        Cursor head = *c;
        ident(&head);
        if (WORD("def") && head.i - start == sizeof("__PACKAGE__") - 1 &&
            starts(c, "__PACKAGE__")) {
            c->i = head.i;
            skip(c);
            if (peek(c) == '<') {
                c->i++;
                TRY(until(c, ">", 1));
                c->i++;
            }
            if (!take(c, ':')) return missing(c);
            skip(c);
            ident(c);
            skip(c);
            if (take(c, '{')) {
                TRY(until(c, "}", 1));
                c->i++;
            } else if (peek(c) != ';') return missing(c);
            part(c, 'd', start, c->i);
            *end = c->i;
            return 1;
        }
        /* Only a parameter group permits a named static function body.
         * Stop before '=' so refinements and dictionaries on the RHS
         * keep the ordinary expression boundary. */
        if (WORD("def") && head.i > start) {
            skip(&head);
            if (peek(&head) == '(' || peek(&head) == '<') {
                TRY(until(&head, "={;}", 1));
                if (take(&head, '{')) {
                    size_t open = head.i - 1;
                    TRY(until(&head, "}", 0));
                    c->i = head.i + 1;
                    part(c, 'f', start, open);
                    *end = c->i;
                    return 1;
                }
            }
        }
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
