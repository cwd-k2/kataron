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
    I32 count = call_pv("Kataron::Runtime::Boundary::match_native", G_SCALAR);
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

static bool k_tag_string(SV *s)
{
    return s && SvPOK(s) && SvCUR(s) && SvCUR(s) == strlen(SvPVX(s));
}

static bool k_descriptor(SV *type, unsigned depth)
{
    if (!type || depth > 96) return FALSE;
    if (!SvROK(type)) {
        if (!k_tag_string(type)) return FALSE;
        const char *tag = SvPVX(type);
        return k_atom(tag) || ((*tag == '#' || *tag == '$') && tag[1]);
    }
    if (SvTYPE(SvRV(type)) != SVt_PVAV || SvMAGICAL(SvRV(type))) return FALSE;
    AV *desc = (AV *)SvRV(type);
    SV **d = AvARRAY(desc);
    SSize_t n = av_count(desc);
    if (n < K_NODE_PAYLOAD || !k_tag_string(d[K_NODE_TAG])) return FALSE;
    const char *tag = SvPVX(d[K_NODE_TAG]);
    SV *source = d[K_NODE_SOURCE];
    if (!source || !SvROK(source) || SvTYPE(SvRV(source)) != SVt_PVAV ||
        SvMAGICAL(SvRV(source))) return FALSE;
    AV *wire = (AV *)SvRV(source);
    if (!k_source_shape(tag, av_count(wire)) || !k_tag_string(AvARRAY(wire)[K_NODE_TAG]) ||
        !strEQ(tag, SvPVX(AvARRAY(wire)[K_NODE_TAG]))) return FALSE;

    SV **payload = d + K_NODE_PAYLOAD;
    SSize_t size = n - K_NODE_PAYLOAD;
    if (strEQ(tag, K_TAG_REFINED))
        return size == K_REFINED_WIDTH && payload[K_REFINED_LABEL] && SvPOK(payload[K_REFINED_LABEL]);
    if (strEQ(tag, K_TAG_ARRAY))
        return size == K_ARRAY_WIDTH && k_descriptor(payload[K_ARRAY_ITEM], depth + 1);
    if (strEQ(tag, K_TAG_RECORD)) {
        if (size % K_RECORD_WIDTH) return FALSE;
        for (SSize_t i = 0; i < size; i += K_RECORD_WIDTH)
            if (!payload[i + K_RECORD_KEY] || !SvPOK(payload[i + K_RECORD_KEY]) ||
                !payload[i + K_RECORD_OPTIONAL] || !k_descriptor(payload[i + K_RECORD_VALUE], depth + 1))
                return FALSE;
        return TRUE;
    }
    if (strEQ(tag, K_TAG_UNION)) {
        if (size % K_UNION_WIDTH) return FALSE;
        for (SSize_t i = 0; i < size; i += K_UNION_WIDTH)
            if (!k_descriptor(payload[i + K_UNION_MEMBER], depth + 1)) return FALSE;
        return TRUE;
    }
    return size == 0;
}

static const char *k_label(SV *type)
{
    if (SvROK(type)) {
        SV **d = AvARRAY((AV *)SvRV(type));
        return strEQ(SvPVX(d[K_NODE_TAG]), K_TAG_REFINED) ? SvPVX(d[K_NODE_PAYLOAD + K_REFINED_LABEL]) : SvPVX(d[K_NODE_TAG]);
    }
    const char *tag = SvPVX(type);
    return *tag == '#' ? K_TAG_VARIANT : *tag == '$' ? K_TAG_VAR : tag;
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
        if (strEQ(t, K_TAG_NEVER)) return FALSE; /* Never */
        return k_accepts(aTHX_ t, value);
    }

    AV *desc = (AV *)SvRV(type);
    SV **d = AvARRAY(desc);
    const char *tag = SvPVX(d[K_NODE_TAG]);
    SV **payload = d + K_NODE_PAYLOAD;
    SSize_t size = av_count(desc) - K_NODE_PAYLOAD;
    if (strEQ(tag, K_TAG_UNION) && size > 0) {
        /* Only monomorphic unions are lowered. A failed generic arm
         * must roll back its tentative bindings in the shared matcher. */
        for (SSize_t i = 0; i < size; i += K_UNION_WIDTH)
            if (k_match(aTHX_ payload[i + K_UNION_MEMBER], value, bindings)) return TRUE;
        return FALSE;
    }
    if (strEQ(tag, K_TAG_ARRAY) || (strEQ(tag, K_TAG_RECORD) && size > 0)) {
        if (!SvROK(value) || SvOBJECT(SvRV(value))) return FALSE;
        SV *container = SvRV(value);
        if (SvMAGICAL(container)) return k_perl_match(aTHX_ d[K_NODE_SOURCE], value, bindings);
        if (strEQ(tag, K_TAG_ARRAY)) {
            if (SvTYPE(container) != SVt_PVAV) return FALSE;
            AV *av = (AV *)container;
            SSize_t n = av_count(av);
            for (SSize_t i = 0; i < n; ++i) {
                SV **slot = av_fetch(av, i, 0);
                SV *v = slot ? *slot : &PL_sv_undef;
                if (!k_element(aTHX_ payload[K_ARRAY_ITEM], v, bindings)) return FALSE;
            }
        } else {
            if (SvTYPE(container) != SVt_PVHV) return FALSE;
            HV *hv = (HV *)container;
            for (SSize_t i = 0; i < size; i += K_RECORD_WIDTH) {
                HE *entry = hv_fetch_ent(hv, payload[i + K_RECORD_KEY], 0, 0);
                if (!entry) {
                    if (SvTRUE(payload[i + K_RECORD_OPTIONAL])) continue;
                    return FALSE;
                }
                SV *v = HeVAL(entry);
                if (!k_element(aTHX_ payload[i + K_RECORD_VALUE], v, bindings)) return FALSE;
            }
        }
        return TRUE;
    }
    return k_perl_match(aTHX_ d[K_NODE_SOURCE], value, bindings);
}
