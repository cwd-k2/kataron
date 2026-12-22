/* A scalar newtype is a brand on a value, never on its storage slot.
 * Perl also propagates value magic through a temporary accumulator for
 * operators, which is inappropriate for nominal identity. */
static void k_propagate(pTHX_ SV *, MAGIC *, SV *, MAGIC *);

static const struct ScalarValueMagicFunctions k_value = {
    .ver = 2, .shape = MGv2s_SCALARVALUE, .debug_name = "Kataron/newtype",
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

static bool k_accepts(pTHX_ const char *t, SV *value)
{
    if (*t == 'A') return TRUE; /* Any */
    if (!SvOK(value)) return *t == 'U';
    if (SvROK(value)) return FALSE;
    SV *brand = k_brand(aTHX_ value);
    if (*t == '#') return brand && strEQ(SvPV_nolen(brand), t + 1);
    if (brand) return FALSE;
    switch (*t) {
    case 'S': return TRUE;
    case 'B': return SvIsBOOL(value);
    case 'N': return looks_like_number(value);
    case 'I':
        if (SvIOK(value)) return TRUE;
        if (looks_like_number(value)) {
            NV num = SvNV(value);
            return Perl_isfinite(num) && Perl_floor(num) == num;
        }
    }
    return FALSE;
}

/* Constructor and extractor XSUBs carry their package-qualified identity
 * on their own CV. The brand name and original payload are shared by copies. */
static const struct CodeMagicFunctions k_factory = {
    .ver = 2, .shape = MGv2s_CODE, .debug_name = "Kataron/newtype_factory",
};
#define K_FACTORY ((const struct MagicFunctions *)&k_factory)

static XS(k_newtype)
{
    dXSARGS;
    MAGIC *factory = sv_magicv2_find_by_funcs((SV *)cv, K_FACTORY);
    if (!factory || items != 1) croak("Kataron: expected one newtype argument");
    SV *name = MgAUXSV(factory);
    SV *out = sv_2mortal(newSVsv(ST(0)));
    if (MgPRIV(factory) == 'u') {
        SV *actual = k_brand(aTHX_ out);
        if (!actual || !sv_eq(actual, name))
            croak("Kataron: %s expected named\n", SvPV_nolen(name));
        sv_magicv2_remove_by_funcs(out, K_VALUE);
        sv_magicv2_remove_by_funcs(out, K_WATCH);
    } else {
        const char *base = MgPRIV(factory) == 'I' ? "Int" : "Str";
        if (!k_accepts(aTHX_ base, out))
            croak("Kataron: %s expected %s\n", SvPV_nolen(name), base);
        /* Signed integer IDs fit in Magic's inline key. Retain scalar
         * snapshots for strings, numeric text, dualvars and large UVs. */
        if (SvIOK(out) && !SvIsUV(out) && !SvPOK(out) && !SvIsBOOL(out)) {
            MAGIC *mg = sv_magicv2_add(out, K_VALUE, MGv2f_WITH_KEYIV, SvREFCNT_inc(name));
            MgKEYIV_set(mg, SvIVX(out));
        } else {
            SV *original = newSVsv(out);
            MAGIC *mg = sv_magicv2_add(out, K_VALUE, MGv2f_WITH_KEYSV, SvREFCNT_inc(name));
            MgKEYSV_set(mg, original);
        }
        sv_magicv2_find_or_add(out, K_WATCH);
    }
    ST(0) = out;
    XSRETURN(1);
}
