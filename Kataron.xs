#include "EXTERN.h"
#include "perl.h"
#include "XSUB.h"
#include "xs/value.h"
#include "xs/contracts.h"
#include "xs/code.h"
#include "xs/optree.h"

static Perl_keyword_plugin_t next_keyword;

/* Only take a statement with a declaration operand. In particular, leave
 * parenthesized calls, fat commas and methods to Perl. */
static int keyword(pTHX_ char *word, STRLEN len, OP **op) {
    const char *p;
    SV *key, *src, *kind, *statement;
    HV *hints;
    I32 ch, braces = 0;
    bool refine, computed = FALSE;
    if (PL_parser->expect != XSTATE || len > 8 || !isLOWER_A(*word))
        goto decline;
    hints = GvHV(PL_hintgv);
    if (!hints || !hv_exists(hints, "Kataron/syntax:on", 17))
        goto decline;
    p = PL_parser->bufptr;
    if (p == PL_parser->bufend || !isBLANK(*p))
        goto decline;
    while (p < PL_parser->bufend && isBLANK(*p)) ++p;
    if (p == PL_parser->bufend ||
        !(*p == '$' || isUPPER_A(*p) ||
          (memEQs(word, len, "goal") && isLOWER_A(*p)) ||
          (memEQs(word, len, "prove") && strchr("!([{", *p))))
        goto decline;
    key = sv_2mortal(newSVpvs("Kataron/"));
    sv_catpvn(key, word, len);
    if (!hv_exists_ent(hints, key, 0))
        goto decline;

    /* parse_fullstmt compiles the generated use in the caller's lexical
     * scope. The ordinary Perl parser owns the whole predicate after 'where'.
     * No quotes, escapes or Perl expressions can enter the quoted payload. */
    refine = memEQs(word,len,"refine");
    kind = sv_2mortal(newSVpvn(word, len));
    src = sv_2mortal(newSVpvs("'"));
    for (;;) {
        ch = lex_peek_unichar(0);
        if (ch < 0) croak("Kataron: missing declaration terminator");
        if (ch == '}' && !braces) {
            if (refine) croak("Kataron: expected where sub { ... }");
            break;
        }
        if (ch == '{') ++braces;
        if (ch == '}') --braces;
        if (ch == ';') {
            if (refine) croak("Kataron: expected where sub { ... }");
            break;
        }
        if (refine && ch == 'w' && SvPVX(src)[SvCUR(src)-1] == ' ') {
            p = PL_parser->bufptr;
            if (PL_parser->bufend - p >= 6 && memEQ(p, "where", 5) && isSPACE_A(p[5])) {
                lex_read_to((char *)p + 5);
                break;
            }
        }
        if (ch == '#') {
            do { ch = lex_read_unichar(0); } while (ch >= 0 && ch != '\n');
            sv_catpvs(src, " ");
            continue;
        }
        if (ch == '$') {
            /* Interpolate only an identifier. A value is passed as data to
             * the declaration parser and never lexed as Perl source. */
            if (strEQ(SvPV_nolen(kind), "prove"))
                croak("Kataron: prove requires a static proposition");
            computed = TRUE;
            lex_read_unichar(0);
            ch = lex_peek_unichar(0);
            if (ch < 0 || !isIDFIRST_A(ch))
                croak("Kataron: expected a scalar name");
            sv_catpvs(src, "' . $");
            do {
                char c = (char)lex_read_unichar(0);
                sv_catpvn(src, &c, 1);
                ch = lex_peek_unichar(0);
            } while (ch >= 0 && isWORDCHAR_A(ch));
            sv_catpvs(src, " . '");
            continue;
        }
        if (ch == 0 || ch > 127 || !(isWORDCHAR_A(ch) || isSPACE_A(ch)
                                    || strchr("(){}[],:?!|.<>-=", ch)))
            croak("Kataron: invalid character in declaration");
        lex_read_unichar(0);
        if (isSPACE_A(ch)) sv_catpvs(src, " ");
        else { char c = (char)ch; sv_catpvn(src, &c, 1); }
    }
    sv_catpvs(src, "'");
    if (refine) sv_catpvs(src, ", ");
    if (ch == '}') sv_catpvs(src, ";");
    statement = sv_2mortal(computed
        ? newSVpvs("Kataron::Keyword::_computed '")
        : newSVpvs("use Kataron::Keyword '"));
    sv_catsv(statement, kind);
    sv_catpvs(statement, "', ");
    sv_catsv(statement, src);
    lex_stuff_sv(statement, 0);
    *op = parse_fullstmt(0);
    if (!*op) *op = newOP(OP_NULL, 0);
    return KEYWORD_PLUGIN_STMT;
decline:
    return next_keyword(aTHX_ word, len, op);
}

MODULE = Kataron PACKAGE = Kataron::Keyword
PROTOTYPES: DISABLE

BOOT:
    wrap_keyword_plugin(keyword, &next_keyword);
    Perl_blockhook_register(aTHX_ &k_hooks);

MODULE = Kataron PACKAGE = Kataron::Magic
PROTOTYPES: DISABLE

SV *
_newtype(SV *name, SV *operation)
    CODE:
        const char *kind = SvPV_nolen(operation);
        if (!strEQ(kind, "Int") && !strEQ(kind, "Str") && !strEQ(kind, "unwrap"))
            croak("Kataron: invalid scalar newtype operation");
        CV *handler = newXS(NULL, k_newtype, __FILE__);
        MAGIC *mg = sv_magicv2_add((SV *)handler, K_FACTORY, 0, newSVsv(name));
        MgPRIV(mg) = *kind;
        RETVAL = newRV_noinc((SV *)handler);
    OUTPUT:
        RETVAL

SV *
_brand(SV *value)
    CODE:
        SV *name = k_brand(aTHX_ value);
        if (!name) XSRETURN_UNDEF;
        RETVAL = newSVsv(name);
    OUTPUT:
        RETVAL

bool
_prepare(SV *ref, SV *name, SV *params, SV *result, ...)
    CODE:
        if (!SvROK(ref) || SvTYPE(SvRV(ref)) != SVt_PVCV)
            croak("Kataron: expected a code reference");
        PERL_UNUSED_VAR(result); /* first element of the contiguous type vector */
        RETVAL = k_prepare(aTHX_ (CV *)SvRV(ref), name, params, &ST(3), items - 4);
    OUTPUT:
        RETVAL

bool
native(SV *ref)
    CODE:
        RETVAL = k_installed(aTHX_ ref) != NULL;
    OUTPUT:
        RETVAL

bool
_apply_proof(SV *ref, SV *name, SV *shape, SV *pads = &PL_sv_undef)
    CODE:
        RETVAL = k_apply_proof(aTHX_ ref, name, shape, pads);
    OUTPUT:
        RETVAL

SV *
_category(SV *value)
    CODE:
        RETVAL = newSV(0);
        k_category(aTHX_ RETVAL, value);
    OUTPUT:
        RETVAL

bool
_primitive(SV *type, SV *value)
    CODE:
        RETVAL = k_accepts(aTHX_ SvPV_nolen(type), value);
    OUTPUT:
        RETVAL

SV *
elision(SV *ref)
    CODE:
        SV **plan = k_installed(aTHX_ ref);
        if (!plan || !SvOK(plan[K_PROOF])) XSRETURN_UNDEF;
        RETVAL = newSVsv(plan[K_PROOF]);
    OUTPUT:
        RETVAL

SV *
pads(SV *ref)
    CODE:
        SV **plan = k_installed(aTHX_ ref);
        AV *records = plan && SvROK(plan[K_PADS]) ? (AV *)SvRV(plan[K_PADS]) : NULL;
        RETVAL = k_pad_snapshot(aTHX_ records, NULL);
    OUTPUT:
        RETVAL

SV *
_optree(SV *ref)
    CODE:
        if (!SvROK(ref) || SvTYPE(SvRV(ref)) != SVt_PVCV) XSRETURN_UNDEF;
        AV *out = newAV();
        if (!k_export_cv(aTHX_ (CV *)SvRV(ref), out)) {
            SvREFCNT_dec(out);
            XSRETURN_UNDEF;
        }
        RETVAL = newRV_noinc((SV *)out);
    OUTPUT:
        RETVAL
