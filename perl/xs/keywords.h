/* The core lexer calls us only for words in Perl code. Leave strings,
 * regexes, POD, data sections and ordinary Perl syntax to that lexer. */
#include "cursor.h"
static Perl_keyword_plugin_t kt_next;

static void kt_blank(char *s, size_t from, size_t to)
{
    for (size_t i = from; i < to; i++)
        if (s[i] != '\n' && s[i] != '\r') s[i] = ' ';
}

/* Runtime declarations need only their value-level names and arities.
 * No descriptor generation or lookup occurs on this path. */
static void kt_declaration(pTHX_ const char *word, size_t len, const kt_part *p)
{
    const char *s = PL_parser->bufptr;
    Cursor lhs = {s, p->key, p->start, NULL, 0, 0};
    Cursor rhs = {s, p->end, p->key+1, NULL, 0, 0};
    size_t first = lhs.i;
    ident(&lhs);
    int n = (int)(lhs.i - first);
    skip(&lhs);
    skip(&rhs);
    SV *code = sv_2mortal(newSVpvs(""));
    if (len == 4 && memEQ(word, "data", 4)) {
        if (!n) croak("Kataron: expected a data type name");
        do {
            kt_part variant;
            if (!kt_variant(s,rhs.n,&rhs.i,&variant))
                croak("Kataron: invalid constructor list");
            size_t at = variant.start;
            int tag = (int)(variant.key - at);
            bool payload = variant.kind;
            if (payload && !SvCUR(code) && rhs.i == rhs.n && tag == n && memEQ(s+at,s+first,n))
                sv_catpvf(code, "BEGIN { Kataron::_extractor(__PACKAGE__, '%.*s') } ",n,s+first);
            sv_catpvf(code, "sub %.*s (%s) { bless ['%.*s'%s], __PACKAGE__.'::%.*s' } ",
                      tag,s+at,payload ? "$v" : "",tag,s+at,payload ? ",$v" : "",n,s+first);
        } while (rhs.i < rhs.n);
    } else if (len == 3 && n) {
        if (peek(&lhs) == '(') {
            size_t args = lhs.i;
            if (group(&lhs, '(', ")") > 0 && take(&lhs, ':')) {
                skip(&lhs);
                if (starts(&lhs, "Prop")) {
                    sv_catpvf(code, "sub %.*s ",n,s+first);
                    sv_catpvn(code,s+args,lhs.i-args);
                    sv_catpvs(code," Bool { scalar(");
                    sv_catpvn(code,s+rhs.i,rhs.n-rhs.i);
                    sv_catpvs(code,") } ");
                }
            }
        } else if (starts(&rhs, "def")) {
            rhs.i += 3;
            skip(&rhs);
            if (peek(&rhs) == '(') {
                sv_catpvf(code, "sub %.*s ",n,s+first);
                sv_catpvn(code,s+rhs.i,rhs.n-rhs.i);
            }
        } else if (starts(&rhs, "+{") && s[first] >= 'a' && s[first] <= 'z') {
            sv_catpvf(code, "sub %.*s () { ",n,s+first);
            sv_catpvn(code,s+rhs.i,rhs.n-rhs.i);
            sv_catpvs(code," } ");
        }
    }
    /* Preserve newlines in skipped declarations, even across chunks. */
    size_t lines = 0;
    for (size_t i = 0; i < p->end; i++) lines += s[i] == '\n';
    for (size_t i = 0; i < SvCUR(code) && lines; i++)
        if (SvPVX(code)[i] == '\n') lines--;
    lex_unstuff(PL_parser->bufptr + p->end);
    while (lines--) sv_catpvs(code,"\n");
    if (SvCUR(code)) lex_stuff_pvn(SvPVX(code), SvCUR(code), lex_bufutf8() ? LEX_STUFF_UTF8 : 0);
}

static int kt_keyword(pTHX_ char *word, STRLEN len, OP **op)
{
#define KT_WORD(w) (len == sizeof(w)-1 && memEQ(word,w,sizeof(w)-1))
    if (!PL_hintgv || !hv_existss(GvHV(PL_hintgv), "Kataron/syntax"))
        return kt_next(aTHX_ word, len, op);
    if (KT_WORD("match") || KT_WORD("decide")) {
        Cursor c = {PL_parser->bufptr, (size_t)(PL_parser->bufend-PL_parser->bufptr),0,NULL,0,0};
        if (!take(&c, '(')) return kt_next(aTHX_ word,len,op);
        lex_stuff_pv(KT_WORD("match") ? "Kataron::_match" : "scalar", 0);
        *op = parse_termexpr(0);
        return KEYWORD_PLUGIN_EXPR;
    }
    kt_part small[16], *parts = small;
    size_t cap = 16, end = 0;
    int count;
    for (;;) {
        char *base = PL_parser->bufptr;
        count = kt_scan(word, len, base, PL_parser->bufend-base, parts, cap, &end);
        if (count == KT_MORE && lex_next_chunk(LEX_KEEP_PREVIOUS)) continue;
        if (count != KT_GROW) break;
        cap *= 2;
        SV *buf = sv_2mortal(newSV(cap * sizeof(kt_part)));
        parts = (kt_part *)SvPVX(buf);
    }
    if (count <= 0) return kt_next(aTHX_ word,len,op);
    if (parts[0].kind == 'd') {
        kt_declaration(aTHX_ word,len,parts);
        *op = newOP(OP_NULL,0);
        return KEYWORD_PLUGIN_STMT;
    }
    char *base = PL_parser->bufptr;
    if (KT_WORD("where")) {
        kt_blank(base,0,parts[count-2].end);
        base[end] = ' ';
        *op = newOP(OP_NULL,0);
        return KEYWORD_PLUGIN_STMT;
    }
    if (KT_WORD("resolve") || KT_WORD("validate")) {
        /* Delay the missing-metadata error until the operation runs. */
        kt_blank(base,0,end);
        lex_stuff_pv(KT_WORD("resolve") ? "Kataron::_unresolved('resolve')->"
                                        : "Kataron::_unresolved('validate')->", 0);
        *op = parse_termexpr(0);
        return KEYWORD_PLUGIN_EXPR;
    }
    if (KT_WORD("sub") && base+end < PL_parser->bufend && base[end] == ';') {
        /* A Perl forward declaration carries no parameter list. */
        Cursor name = {base,end,0,NULL,0,0};
        skip(&name);
        ident(&name);
        while (starts(&name,"::")) { name.i += 2; ident(&name); }
        kt_blank(base,name.i,end);
    }
    for (int i = 0; i < count; i++)
        if (parts[i].kind != '_') kt_blank(base,parts[i].start,parts[i].end);
    return kt_next(aTHX_ word,len,op);
#undef KT_WORD
}
