/* Share categories with the Perl validator. Bind on first use and
 * compare in place on subsequent elements without allocating a new SV. */
static bool k_category(pTHX_ SV *slot, SV *value)
{
    SV *brand = k_brand(aTHX_ value);
    const char *name;
    if (brand) name = Perl_form(aTHX_ "named:%" SVf, SVfARG(brand));
    else if (!SvOK(value)) name = "Undef";
    else if (SvROK(value)) name = sv_reftype(SvRV(value), TRUE);
    else if (SvIsBOOL(value)) name = "Bool";
    else name = (SvIOK(value) || SvNOK(value)) ? "Num" : "Str";
    if (SvOK(slot)) return SvPOK(slot) && strEQ(SvPVX(slot), name);
    sv_setpv(slot, name);
    return TRUE;
}

/* Call only the validator for this subtree. The caller's CV, argument
 * binding and return context stay in Perl's original frame. */
static bool k_perl_match(pTHX_ SV *type, SV *value, SV *bindings)
{
    ENTER;
    SAVETMPS;
    PUSHMARK(PL_stack_sp);
    rpp_xpush_1(type);
    rpp_xpush_1(value);
    rpp_xpush_1(bindings ? bindings : sv_2mortal(newRV_noinc((SV *)newHV())));
    I32 count = call_pv("Kataron::Boundary::matches", G_SCALAR);
    if (count != 1) croak("Kataron: invalid validator response");
    bool ok = SvTRUE(*PL_stack_sp);
    rpp_popfree_1();
    FREETMPS;
    LEAVE;
    return ok;
}

static bool k_bind(pTHX_ SV *bindings, const char *key, SV *value)
{
    if (!bindings || !SvROK(bindings) || SvTYPE(SvRV(bindings)) != SVt_PVHV)
        croak("Kataron: missing generic bindings");
    SV **slot = hv_fetch((HV *)SvRV(bindings), key, strlen(key), 1);
    return k_category(aTHX_ *slot, value);
}

static bool k_descriptor(SV *type, unsigned depth)
{
    if (!type || depth > 96) return FALSE;
    if (!SvROK(type)) return SvPOK(type) && SvCUR(type);
    if (SvTYPE(SvRV(type)) != SVt_PVAV || SvMAGICAL(SvRV(type))) return FALSE;
    AV *desc = (AV *)SvRV(type);
    SV **d = AvARRAY(desc);
    SSize_t n = av_count(desc);
    if (n < 2 || !d[0] || !SvPOK(d[0]) || !d[1] || !SvROK(d[1])) return FALSE;
    if (strEQ(SvPVX(d[0]), "refined")) return n == 3 && d[2] && SvPOK(d[2]);
    if (strEQ(SvPVX(d[0]), "array")) return n == 3 && k_descriptor(d[2], depth+1);
    if (strEQ(SvPVX(d[0]), "record")) {
        if ((n-2) % 3) return FALSE;
        for (SSize_t i = 2; i < n; i += 3)
            if (!d[i] || !SvPOK(d[i]) || !d[i+1] || !k_descriptor(d[i+2], depth+1))
                return FALSE;
    } else if (strEQ(SvPVX(d[0]), "union")) {
        for (SSize_t i = 2; i < n; ++i)
            if (!k_descriptor(d[i], depth+1)) return FALSE;
    }
    return TRUE;
}

static const char *k_label(SV *type)
{
    if (SvROK(type)) {
        SV **d = AvARRAY((AV *)SvRV(type));
        return strEQ(SvPVX(d[0]), "refined") ? SvPVX(d[2]) : SvPVX(d[0]);
    }
    const char *tag = SvPVX(type);
    return *tag == '#' ? "variant" : *tag == '$' ? "var" : tag;
}

/* A user predicate or tied FETCH can remove its parent element while
 * we are walking a nested container. Keep that reference alive. */
static bool k_needs_snapshot(pTHX_ SV *type, SV *value)
{
    return SvROK(type) || (SvGMAGICAL(value) && !sv_magicv2_find_by_funcs(value, K_VALUE));
}

static bool k_match(pTHX_ SV *, SV *, SV *);

static bool k_element(pTHX_ SV *type, SV *value, SV *bindings)
{
    if (k_needs_snapshot(aTHX_ type, value)) value = sv_mortalcopy(value);
    return k_match(aTHX_ type, value, bindings);
}

static bool k_match(pTHX_ SV *type, SV *value, SV *bindings)
{
    if (!SvROK(type)) {
        const char *t = SvPVX(type);
        if (*t == '$') return k_bind(aTHX_ bindings, t + 1, value);
        if (*t == 'C') return SvROK(value) && !SvOBJECT(SvRV(value))
                          && SvTYPE(SvRV(value)) == SVt_PVCV;
        if (*t == 'N' && t[1] == 'e') return FALSE; /* Never */
        return k_accepts(aTHX_ t, value);
    }

    AV *desc = (AV *)SvRV(type);
    SV **d = AvARRAY(desc);
    const char *tag = SvPVX(d[0]);
    SSize_t size = av_count(desc);
    if (strEQ(tag, "union") && size > 2) {
        /* Only monomorphic unions are lowered. A failed generic arm
         * must roll back its tentative bindings in Runtime::matches. */
        for (SSize_t i = 2; i < size; ++i)
            if (k_match(aTHX_ d[i], value, bindings)) return TRUE;
        return FALSE;
    }
    if (strEQ(tag, "array") || (strEQ(tag, "record") && size > 2)) {
        if (!SvROK(value) || SvOBJECT(SvRV(value))) return FALSE;
        SV *container = SvRV(value);
        if (SvMAGICAL(container)) return k_perl_match(aTHX_ d[1], value, bindings);
        if (*tag == 'a') {
            if (SvTYPE(container) != SVt_PVAV) return FALSE;
            AV *av = (AV *)container;
            SSize_t n = av_count(av);
            for (SSize_t i = 0; i < n; ++i) {
                SV **slot = av_fetch(av, i, 0);
                SV *v = slot ? *slot : &PL_sv_undef;
                if (!k_element(aTHX_ d[2], v, bindings)) return FALSE;
            }
        } else {
            if (SvTYPE(container) != SVt_PVHV) return FALSE;
            HV *hv = (HV *)container;
            for (SSize_t i = 2; i < size; i += 3) {
                HE *entry = hv_fetch_ent(hv, d[i], 0, 0);
                if (!entry) {
                    if (SvTRUE(d[i+1])) continue;
                    return FALSE;
                }
                SV *v = HeVAL(entry);
                if (!k_element(aTHX_ d[i+2], v, bindings)) return FALSE;
            }
        }
        return TRUE;
    }
    return k_perl_match(aTHX_ d[1], value, bindings);
}
