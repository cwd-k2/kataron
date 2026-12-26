/* A scalar constructor tag is a brand on a value, never on its storage slot.
 * Perl also propagates value magic through a temporary accumulator for
 * operators, which is inappropriate for nominal identity. */
static void k_propagate(pTHX_ SV *, MAGIC *, SV *, MAGIC *);

static const struct ScalarValueMagicFunctions k_value = {
    .ver = 2, .shape = MGv2s_SCALARVALUE, .debug_name = "Kataron/scalar_value",
    .propagate = k_propagate,
};
#define K_VALUE ((const struct MagicFunctions *)&k_value)

/* Some in-place operations can retain magic. Compare to the original
 * scalar without invoking get magic or converting a string to a number. */
static bool k_unchanged(pTHX_ SV *value, MAGIC *mg)
{
    if (MgPRIV(mg) || !SvOK(value) || SvROK(value)) return FALSE;
    if (MgHasKEYIV(mg))
        return SvIOK(value) && !SvIsUV(value) && SvIVX(value) == MgKEYIV(mg);
    SV *original = MgKEYSV(mg);
    if (SvIOK(original) && SvIOK(value) && !SvPOK(original) && !SvPOK(value)) {
        return SvIsUV(original) == SvIsUV(value) && SvIVX(original) == SvIVX(value);
    }
    return sv_eq_flags(value, original, 0);
}

static SV *k_brand(pTHX_ SV *value)
{
    if (!SvMAGICAL(value)) return NULL;
    MAGIC *mg = sv_magicv2_find_by_funcs(value, K_VALUE);
    return mg && k_unchanged(aTHX_ value, mg) ? MgAUXSV(mg) : NULL;
}

/* A post-write hook can invalidate evidence, even though it cannot
 * reject a store. Never resurrect an ID after e.g. ++ followed by --.
 * Keep the old node inert during mg_set's iteration over the magic list. */
static void k_invalidate(pTHX_ SV *value, MAGIC *watch)
{
    MAGIC *mg = sv_magicv2_find_by_funcs(value, K_VALUE);
    if (mg && !k_unchanged(aTHX_ value, mg)) MgPRIV(mg) = 1;
    if (!mg || MgPRIV(mg)) sv_magicv2_remove(value, watch);
}

static const struct ScalarVarMagicFunctions k_watch = {
    .ver = 2, .shape = MGv2s_SCALARVAR, .debug_name = "Kataron/invalidate",
    .post_set = k_invalidate,
};
#define K_WATCH ((const struct MagicFunctions *)&k_watch)

static void k_propagate(pTHX_ SV *from, MAGIC *mg, SV *to, MAGIC *unused)
{
    PERL_UNUSED_ARG(unused);
    if (MgPRIV(mg) || to == PL_valuemagic_annotations || from == PL_valuemagic_annotations
        || to == from || !SvOK(to) || SvROK(to) || SvTYPE(to) > SVt_PVMG)
        return;
    /* An assignment removes value magic but leaves the slot watcher.
     * Recognize that common case before adding the new value node. */
    if (!k_unchanged(aTHX_ to, mg)) return;
    bool watched = FALSE;
    if (SvMAGICAL(to)) {
        for (MAGIC *old = SvMAGIC(to); old; old = old->mg_moremagic) {
            if (!MgIsV2(old)) continue;
            if (MgFUNCS(old) == K_VALUE) return;
            if (MgFUNCS(old) == K_WATCH) watched = TRUE;
        }
    }
    magicv2_copy(to, from, mg);
    if (!watched) sv_magicv2_add(to, K_WATCH, 0, NULL);
}

/* A dualvar can carry an integer even when its display text is nonnumeric.
 * Int must imply Num for both boundary checks and generic categories. */
static bool k_numeric(pTHX_ SV *value)
{
    return SvIOK(value) || SvNOK(value) || looks_like_number(value);
}

static bool k_accepts(pTHX_ const char *t, SV *value)
{
    if (strEQ(t, K_TAG_ANY)) return TRUE; /* Any */
    if (!SvOK(value)) return strEQ(t, K_TAG_UNDEF);
    if (SvROK(value)) return FALSE;
    SV *brand = k_brand(aTHX_ value);
    if (*t == '#') return brand && strEQ(SvPV_nolen(brand), t + 1);
    if (brand) return FALSE;
    if (strEQ(t, K_TAG_STR)) return TRUE;
    if (strEQ(t, K_TAG_BOOL)) return SvIsBOOL(value);
    if (strEQ(t, K_TAG_NUM)) return k_numeric(aTHX_ value);
    if (strEQ(t, K_TAG_INT)) {
        if (SvIOK(value)) return TRUE;
        if (k_numeric(aTHX_ value)) {
            NV num = SvNV(value);
            return Perl_isfinite(num) && Perl_floor(num) == num;
        }
    }
    return FALSE;
}

/* Constructor and extractor XSUBs carry their package-qualified identity
 * on their own CV. The brand name and original payload are shared by copies. */
static const struct CodeMagicFunctions k_factory = {
    .ver = 2, .shape = MGv2s_CODE, .debug_name = "Kataron/scalar_factory",
};
#define K_FACTORY ((const struct MagicFunctions *)&k_factory)

static bool k_plain_iv(pTHX_ SV *value)
{
    return SvIOK_notUV(value) && !SvPOK(value) && !SvNOK(value) && !SvIsBOOL(value);
}

static SV *k_unwrap(pTHX_ SV *name, SV *value)
{
    SvGETMAGIC(value);
    SV *actual = k_brand(aTHX_ value);
    if (!actual || !sv_eq(actual, name))
        croak("Kataron: %s expected named\n", SvPV_nolen(name));

    /* Avoid copying and immediately removing two magic nodes. Other
     * magic (including taint) requires the ordinary Perl copy path. */
    if (k_plain_iv(aTHX_ value)) {
        MAGIC *mg = SvMAGIC(value);
        while (mg && MgIsV2(mg) && (MgFUNCS(mg) == K_VALUE || MgFUNCS(mg) == K_WATCH))
            mg = mg->mg_moremagic;
        if (!mg) return newSViv(SvIVX(value));
    }
    SV *out = newSVsv_nomg(value);
    sv_magicv2_remove_by_funcs(out, K_VALUE);
    sv_magicv2_remove_by_funcs(out, K_WATCH);
    return out;
}

static XS(k_scalar_factory)
{
    dXSARGS;
    MAGIC *factory = sv_magicv2_find_by_funcs((SV *)cv, K_FACTORY);
    if (!factory || items != 1) croak("Kataron: expected one constructor argument");
    SV *name = MgAUXSV(factory);
    if (MgPRIV(factory) == 'u') {
        SV *plain = k_unwrap(aTHX_ name, ST(0));
        ST(0) = sv_2mortal(plain);
        XSRETURN(1);
    }
    SV *out = sv_2mortal(newSVsv(ST(0)));
    const char *base = MgPRIV(factory) == 'I' ? K_TAG_INT : K_TAG_STR;
    if (!k_accepts(aTHX_ base, out))
        croak("Kataron: %s expected %s\n", SvPV_nolen(name), base);
    /* Signed integer IDs fit in Magic's inline key. Retain scalar
     * snapshots for strings, numeric text, dualvars and large UVs. */
    if (k_plain_iv(aTHX_ out)) {
        MAGIC *mg = sv_magicv2_add(out, K_VALUE, MGv2f_WITH_KEYIV, SvREFCNT_inc(name));
        MgKEYIV_set(mg, SvIVX(out));
    } else {
        SV *original = newSVsv(out);
        MAGIC *mg = sv_magicv2_add(out, K_VALUE, MGv2f_WITH_KEYSV, SvREFCNT_inc(name));
        MgKEYSV_set(mg, original);
    }
    sv_magicv2_find_or_add(out, K_WATCH);
    ST(0) = out;
    XSRETURN(1);
}

/* Perl normally discards value magic before a store. Reuse the two
 * existing nodes only for a live signed ID with no other magic. */
static MAGIC *k_integer_id(pTHX_ SV *sv)
{
    if (SvTYPE(sv) != SVt_PVMG || !SvMAGICAL(sv) || SvREADONLY(sv) || SvIsCOW(sv) || SvROK(sv) ||
        !k_plain_iv(aTHX_ sv)) return NULL;
    MAGIC *a = SvMAGIC(sv), *b = a ? a->mg_moremagic : NULL;
    if (!b || b->mg_moremagic || !MgIsV2(a) || !MgIsV2(b)) return NULL;
    MAGIC *value = MgFUNCS(a) == K_WATCH ? b : a;
    MAGIC *watch = value == a ? b : a;
    if (MgFUNCS(value) != K_VALUE || MgFUNCS(watch) != K_WATCH ||
        !MgHasKEYIV(value) || MgPRIV(value) || MgKEYIV(value) != SvIVX(sv)) return NULL;
    return value;
}

static OP *k_store(pTHX)
{
    SV *to = PAD_SVl(PL_op->op_targ);
    if (LIKELY(!SvMAGICAL(to))) return PL_ppaddr[OP_PADSV_STORE](aTHX);
    SV *from = *PL_stack_sp;
    MAGIC *dst = k_integer_id(aTHX_ to);
    MAGIC *src = dst ? k_integer_id(aTHX_ from) : NULL;
    if (!src || TAINTING_get || MgAUXSV(src) != MgAUXSV(dst))
        return PL_ppaddr[OP_PADSV_STORE](aTHX);

    sv_setiv(to, SvIVX(from));
    MgKEYIV_set(dst, SvIVX(to));
    rpp_popfree_1_NN();
    return PL_op->op_next;
}
