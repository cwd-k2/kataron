/* CV plan finalized at CHECK. The two GVs are interpreter-local handles
 * for the same dynamically scoped bindings used by annotated locals. */
static const struct CodeMagicFunctions k_code;
#define K_CODE ((const struct MagicFunctions *)&k_code)
enum { K_SAFE = 1, K_PENDING, K_INSTALLED };
enum { K_NAME, K_PARAMS, K_CURRENT_GV, K_PARAMS_GV, K_PADS, K_PROOF, K_RESULT, K_ARGS };

#include "proof.h"
#include "pads.h"
#include "witness.h"

static OP *k_return(pTHX);

/* Walk structural children, never op_next (which may contain loops).
 * Validate first, install only after attributes and optimization finish. */
enum k_walk { K_INSPECT, K_STORES, K_CONTRACT };
static bool k_walk_ops(OP *op, unsigned depth, enum k_walk mode)
{
    if (!op || depth > 96) return FALSE;
    switch (op->op_type) {
    case OP_GOTO: case OP_SUBST: case OP_PUSHDEFER: case OP_ENTERTRYCATCH:
        return FALSE;
    case OP_PADSV_STORE:
        if (mode != K_INSPECT && k_stock(op, OP_PADSV_STORE) &&
            !(op->op_private & (OPpLVAL_INTRO | OPpPAD_STATE)) &&
            (op->op_flags & OPf_WANT) == OPf_WANT_VOID &&
            (op->op_flags & OPf_KIDS) && k_stock(cUNOPx(op)->op_first, OP_PADSV))
            op->op_ppaddr = k_store;
        break;
    case OP_RETURN:
        if (mode == K_CONTRACT) op->op_ppaddr = k_return;
        else if (op->op_ppaddr != PL_ppaddr[OP_RETURN]) return FALSE;
        break;
    }
    if (op->op_flags & OPf_KIDS) {
        for (OP *kid = cUNOPx(op)->op_first; kid; kid = OpSIBLING(kid))
            if (!k_walk_ops(kid, depth + 1, mode)) return FALSE;
    }
    return TRUE;
}

static OP *k_pre(pTHX_ SV *cv, OP *body, MAGIC *mg)
{
    PERL_UNUSED_ARG(cv);
    if (k_walk_ops(body, 0, K_INSPECT)) MgPRIV(mg) = K_SAFE;
    return body;
}

static OP *k_entry(CV *cv)
{
    OP *op = k_statement(CvSTART(cv));
    OP *end = CvROOT(cv);
    if (!k_stock(op, OP_MULTIPARAM) || !k_stock(end, OP_LEAVESUB) ||
        !k_walk_ops(end, 0, K_INSPECT)) return NULL;
    return op;
}

static bool k_prepare(pTHX_ CV *cv, SV *name, SV *params, SV **types, size_t n)
{
    MAGIC *mg = sv_magicv2_find_by_funcs((SV *)cv, K_CODE);
    if (!mg || MgPRIV(mg) != K_SAFE || cv != PL_compcv ||
        CvLVALUE(cv) || CvISXSUB(cv) || !SvPOK(name) ||
        !SvROK(params) || SvTYPE(SvRV(params)) != SVt_PVAV) return FALSE;
    for (size_t i = 0; i <= n; ++i)
        if (!k_descriptor(types[i], 0)) return FALSE;
    OP *entry = k_entry(cv);
    if (!entry) return FALSE;
    struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    if (aux->n_named || aux->slurpy || aux->n_positional != n || aux->min_args != n)
        return FALSE;
    for (size_t i = 0; i < n; ++i)
        if (!aux->param_padix[i]) return FALSE;

    AV *plan = newAV();
    av_extend(plan, K_RESULT + n);
    av_push(plan, newSVsv(name));
    bool generic = av_count((AV *)SvRV(params)) != 0;
    av_push(plan, generic ? newSVsv(params) : newSV(0));
    av_push(plan, generic ? SvREFCNT_inc((SV *)gv_fetchpvs("Kataron::Runtime::current", GV_ADD, SVt_PV))
                          : newSV(0));
    av_push(plan, generic ? SvREFCNT_inc((SV *)gv_fetchpvs("Kataron::Runtime::parameters", GV_ADD, SVt_PV))
                          : newSV(0));
    av_push(plan, newSV(0)); /* K_PADS */
    av_push(plan, newSV(0)); /* K_PROOF */
    for (size_t i = 0; i <= n; ++i) av_push(plan, newSVsv(types[i]));
    MgAUXSV_set(mg, (SV *)plan);
    MgPRIV(mg) = K_PENDING;
    return TRUE;
}

static SV **k_installed(pTHX_ SV *ref)
{
    if (!SvROK(ref) || SvTYPE(SvRV(ref)) != SVt_PVCV) return NULL;
    MAGIC *mg = sv_magicv2_find_by_funcs(SvRV(ref), K_CODE);
    return mg && MgPRIV(mg) == K_INSTALLED ? AvARRAY((AV *)MgAUXSV(mg)) : NULL;
}

static SV **k_plan(pTHX_ const PERL_CONTEXT *cx)
{
    if (CxTYPE(cx) != CXt_SUB || !cx->blk_sub.cv)
        croak("Kataron: expected a subroutine frame");
    MAGIC *mg = sv_magicv2_find_by_funcs((SV *)cx->blk_sub.cv, K_CODE);
    if (!mg || MgPRIV(mg) != K_INSTALLED)
        croak("Kataron: missing CV contract");
    return AvARRAY((AV *)MgAUXSV(mg));
}

static OP *k_arguments(pTHX)
{
    struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(PL_op)->op_aux;
    OP *next = PL_ppaddr[OP_MULTIPARAM](aTHX);
    SV **plan = k_plan(aTHX_ CX_CUR());
    SV *bindings = NULL, *category = NULL;
    if (SvOK(plan[K_PROOF]) && SvOK(plan[K_PARAMS]) && av_count((AV *)SvRV(plan[K_PARAMS])) == 1) {
        /* One variable and no reads after entry: no dynamic scope or hash. */
        category = sv_newmortal();
    } else if (SvOK(plan[K_PARAMS])) {
        /* save_scalar has the lifetime of this call, including early
         * returns, recursion and exception unwinding. */
        sv_setsv(save_scalar((GV *)plan[K_PARAMS_GV]), plan[K_PARAMS]);
        bindings = save_scalar((GV *)plan[K_CURRENT_GV]);
        sv_setrv_noinc(bindings, (SV *)newHV());
    }
    for (size_t i = 0; i < aux->n_positional; ++i) {
        SV *type = plan[K_ARGS+i];
        SV *value = PAD_SVl(aux->param_padix[i]);
        bool ok = category && *SvPVX(type) == '$'
            ? k_category(aTHX_ category, value)
            : k_match(aTHX_ type, value, bindings);
        if (!ok)
            croak("Kataron: %s argument %lu expected %s\n",
                  SvPVX(plan[K_NAME]), (unsigned long)i+1, k_label(type));
    }
    return next;
}

/* pp_return may bypass leavesub altogether. Its result list begins at
 * TOPMARK, above any loop temporaries. Leave unwinding to Perl. */
static void k_check_result(pTHX_ const PERL_CONTEXT *cx, Stack_off_t mark)
{
    if (cx->blk_gimme == G_VOID) return;
    SV **plan = k_plan(aTHX_ cx);
    SV *type = plan[K_RESULT];
    if (!SvROK(type) && strEQ(SvPVX(type), K_TAG_VOID)) {
        rpp_popfree_to(PL_stack_base + mark);
        return;
    }
    SSize_t count = PL_stack_sp - PL_stack_base - mark;
    if (cx->blk_gimme == G_LIST && count != 1)
        croak("Kataron: %s expected one result\n", SvPVX(plan[K_NAME]));
    SV *value = count ? *PL_stack_sp : &PL_sv_undef;
    /* A validator can assign to the original return slot. Materialize
     * its value before any callback so Perl returns what we checked. */
    if (count && k_needs_snapshot(aTHX_ type, value)) {
        value = newSVsv(value);
        rpp_replace_1_1_norc(value);
    }
    SV *bindings = SvOK(plan[K_PARAMS]) ? GvSV((GV *)plan[K_CURRENT_GV]) : NULL;
    if (!k_match(aTHX_ type, value, bindings))
        croak("Kataron: %s return expected %s\n", SvPVX(plan[K_NAME]), k_label(type));
}

static OP *k_return(pTHX)
{
    I32 ix = PL_curstackinfo->si_cxsubix;
    /* return inside eval exits that eval rather than the surrounding CV. */
    if (ix >= 0 && CxTYPE(&cxstack[ix]) == CXt_SUB)
        k_check_result(aTHX_ &cxstack[ix], TOPMARK);
    return PL_ppaddr[OP_RETURN](aTHX);
}

static OP *k_result(pTHX)
{
    PERL_CONTEXT *cx = CX_CUR();
    k_check_result(aTHX_ cx, cx->blk_oldsp);
    return PL_ppaddr[OP_LEAVESUB](aTHX);
}

static bool k_elision_enabled(pTHX)
{
    const char *value = PerlEnv_getenv("KATARON_NO_ELISION");
    return !value || !strEQ(value, "1");
}

/* Up to CHECK the ordinary exit remains checked, including BEGIN calls.
 * Never replace another extension's dispatcher or change argument checks. */
static bool k_apply_proof(pTHX_ SV *ref, SV *name, SV *shape, SV *pads)
{
    SV **plan = k_installed(aTHX_ ref);
    if (!k_elision_enabled(aTHX) || PL_phase != PERL_PHASE_CHECK || !plan ||
        SvOK(plan[K_PROOF]) || SvOK(plan[K_PADS]) || SvOK(plan[K_PARAMS]) || !sv_eq(name, plan[K_NAME])) return FALSE;
    CV *cv = (CV *)SvRV(ref);
    OP *entry = k_statement(CvSTART(cv)), *end = CvROOT(cv);
    if (!entry || entry->op_type != OP_MULTIPARAM || !SvPOK(shape)) return FALSE;
    struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    if ((aux->n_positional ? entry->op_ppaddr != k_arguments : !k_stock(entry, OP_MULTIPARAM)) ||
        !end || end->op_type != OP_LEAVESUB || end->op_ppaddr != k_result) return FALSE;

    k_pad_map map = {0};
    if (!k_init_pads(aTHX_ &map, cv, pads) ||
        !k_matches_proof(aTHX_ cv, entry, plan, shape, &map)) return FALSE;
    if (map.size) {
        k_install_pads(aTHX_ plan, &map); /* Stores only. Keep the exit check. */
    } else {
        sv_setpvs(plan[K_PROOF], "rust");
        end->op_ppaddr = PL_ppaddr[OP_LEAVESUB];
    }
    return TRUE;
}

static MAGIC *k_post(pTHX_ SV *cv, SV *compcv, MAGIC *mg)
{
    if (MgPRIV(mg) != K_PENDING) {
        if (MgPRIV(mg) == K_SAFE && !TAINTING_get && cv == compcv)
            k_walk_ops(CvROOT((CV *)cv), 0, K_STORES);
        return NULL;
    }
    OP *entry = k_entry((CV *)cv), *end = CvROOT((CV *)cv);
    if (cv != compcv || !entry)
        croak("Kataron: CV changed during attribute processing");
    SV **plan = AvARRAY((AV *)MgAUXSV(mg));
    const char *proven = k_elision_enabled(aTHX) ? k_prove(aTHX_ (CV *)cv, entry, end, plan) : NULL;
    if (proven) sv_setpv(plan[K_PROOF], proven);
    struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    /* A lone generic parameter has no other input to constrain it. */
    bool free_input = proven && aux->n_positional == 1 && *SvPVX(plan[K_ARGS]) == '$';
    if (aux->n_positional && !free_input) entry->op_ppaddr = k_arguments;
    if (!proven) {
        k_walk_ops(end, 0, K_CONTRACT);
        end->op_ppaddr = k_result;
    }
    MgPRIV(mg) = K_INSTALLED;
    return mg;
}

static MAGIC *k_clone(pTHX_ SV *cv, SV *proto, MAGIC *mg)
{
    return MgPRIV(mg) == K_INSTALLED ? magicv2_copy(cv, proto, mg) : NULL;
}

static const struct CodeMagicFunctions k_code = {
    .ver = 2, .shape = MGv2s_CODE, .debug_name = "Kataron/contract",
    .pre_newcv = k_pre, .post_newcv = k_post, .clone_cv = k_clone,
};

/* Attributes arrive too late for pre_newcv. Arm the compiling CV once
 * inside the generated native scope, before Perl finalizes the sub. */
static void k_start(pTHX_ int full)
{
    PERL_UNUSED_ARG(full);
    if (!PL_compcv || PL_compcv == PL_main_cv || !PL_hintgv) return;
    HV *hints = GvHV(PL_hintgv);
    if (hints && hv_exists(hints, "Kataron/runtime", 15))
        sv_magicv2_find_or_add((SV *)PL_compcv, K_CODE);
}

static BHK k_hooks = { .bhk_flags = BHKf_bhk_start, .bhk_start = k_start };
