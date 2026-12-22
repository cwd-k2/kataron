/* Immutable plan on the CV. The two GVs are interpreter-local handles
 * for the same dynamically scoped bindings used by annotated locals. */
static const struct CodeMagicFunctions k_code;
#define K_CODE ((const struct MagicFunctions *)&k_code)
enum { K_SAFE = 1, K_PENDING, K_INSTALLED };
enum { K_NAME, K_PARAMS, K_CURRENT_GV, K_PARAMS_GV, K_PROOF, K_RESULT, K_ARGS };

static OP *k_return(pTHX);

/* Walk structural children, never op_next (which may contain loops).
 * Validate first, install only after attributes and optimization finish. */
static bool k_exits(OP *op, unsigned depth, bool install)
{
    if (!op || depth > 96) return FALSE;
    switch (op->op_type) {
    case OP_GOTO: case OP_SUBST: case OP_PUSHDEFER: case OP_ENTERTRYCATCH:
        return FALSE;
    case OP_RETURN:
        if (install) op->op_ppaddr = k_return;
        else if (op->op_ppaddr != PL_ppaddr[OP_RETURN]) return FALSE;
        break;
    }
    if (op->op_flags & OPf_KIDS) {
        for (OP *kid = cUNOPx(op)->op_first; kid; kid = OpSIBLING(kid))
            if (!k_exits(kid, depth + 1, install)) return FALSE;
    }
    return TRUE;
}

static OP *k_pre(pTHX_ SV *cv, OP *body, MAGIC *mg)
{
    PERL_UNUSED_ARG(cv);
    if (k_exits(body, 0, FALSE)) MgPRIV(mg) = K_SAFE;
    return body;
}

static OP *k_entry(CV *cv)
{
    OP *op = CvSTART(cv);
    if (op && op->op_type == OP_NEXTSTATE) op = op->op_next;
    return op && op->op_type == OP_MULTIPARAM ? op : NULL;
}

static bool k_prepare(pTHX_ CV *cv, SV *name, SV *params, SV **types, size_t n)
{
    MAGIC *mg = sv_magicv2_find_by_funcs((SV *)cv, K_CODE);
    if (!mg || MgPRIV(mg) != K_SAFE || cv != PL_compcv ||
        CvLVALUE(cv) || CvISXSUB(cv) || !SvPOK(name) ||
        !SvROK(params) || SvTYPE(SvRV(params)) != SVt_PVAV) return FALSE;
    for (size_t i = 0; i <= n; ++i)
        if (!k_descriptor(types[i], 0)) return FALSE;
    OP *entry = k_entry(cv), *end = CvROOT(cv);
    if (!entry || entry->op_ppaddr != PL_ppaddr[OP_MULTIPARAM] ||
        !end || end->op_type != OP_LEAVESUB || end->op_ppaddr != PL_ppaddr[OP_LEAVESUB]
        || !k_exits(end, 0, FALSE)) return FALSE;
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
    av_push(plan, newSV(0));
    for (size_t i = 0; i <= n; ++i) av_push(plan, newSVsv(types[i]));
    MgAUXSV_set(mg, (SV *)plan);
    MgPRIV(mg) = K_PENDING;
    return TRUE;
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
    SV *bindings = NULL;
    if (SvOK(plan[K_PARAMS])) {
        /* save_scalar has the lifetime of this call, including early
         * returns, recursion and exception unwinding. */
        sv_setsv(save_scalar((GV *)plan[K_PARAMS_GV]), plan[K_PARAMS]);
        bindings = save_scalar((GV *)plan[K_CURRENT_GV]);
        sv_setrv_noinc(bindings, (SV *)newHV());
    }
    for (size_t i = 0; i < aux->n_positional; ++i) {
        SV *type = plan[K_ARGS+i];
        if (!k_match(aTHX_ type, PAD_SVl(aux->param_padix[i]), bindings))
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
    if (!SvROK(type) && *SvPVX(type) == 'V') {
        rpp_popfree_to(PL_stack_base + mark);
        return;
    }
    SSize_t count = PL_stack_sp - PL_stack_base - mark;
    if (cx->blk_gimme == G_LIST && count != 1)
        croak("Kataron: %s expected one result\n", SvPVX(plan[K_NAME]));
    SV *value = count ? *PL_stack_sp : &PL_sv_undef;
    /* A validator can assign to the original return slot. Materialize
     * its value before any callback so Perl returns what we checked. */
    if (count && (SvROK(type) ||
        (SvGMAGICAL(value) && !sv_magicv2_find_by_funcs(value, K_VALUE)))) {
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

/* Local evidence from the finalized, executable chain. No source-file
 * assumptions: one read of a bound pad or one immutable scalar literal,
 * with no intervening call, write, branch or second result. */
static bool k_prove(pTHX_ CV *cv, OP *entry, OP *end, SV **plan)
{
    OP *read = entry->op_next;
    if (read && read->op_type == OP_NEXTSTATE && read->op_ppaddr == PL_ppaddr[OP_NEXTSTATE])
        read = read->op_next;
    if (!read || read->op_next != end || read->op_ppaddr != PL_ppaddr[read->op_type] ||
        (read->op_flags & (OPf_MOD | OPf_REF | OPf_SPECIAL))) return FALSE;
    SV *result = plan[K_RESULT];
    if (SvROK(result) || *SvPVX(result) == 'V') return FALSE;
    if (read->op_type == OP_PADSV && !(read->op_private & OPpLVAL_INTRO)) {
        struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
        /* A later argument validator could run arbitrary Perl. */
        if (aux->n_positional != 1 || aux->param_padix[0] != read->op_targ) return FALSE;
        SV *arg = plan[K_ARGS];
        if (!SvROK(arg) && sv_eq(arg, result)) {
            sv_setpvs(plan[K_PROOF], "parameter");
            return TRUE;
        }
    }
    if (read->op_type == OP_CONST && *SvPVX(result) != '$') {
        SV *literal = cSVOPx(read)->op_sv;
#ifdef USE_ITHREADS
        if (!literal) literal = PAD_BASE_SV(CvPADLIST(cv), read->op_targ);
#endif
        if (literal && SvREADONLY(literal) && !SvMAGICAL(literal) && !SvROK(literal)
            && k_match(aTHX_ result, literal, NULL)) {
            sv_setpvs(plan[K_PROOF], "constant");
            return TRUE;
        }
    }
    return FALSE;
}

static MAGIC *k_post(pTHX_ SV *cv, SV *compcv, MAGIC *mg)
{
    if (MgPRIV(mg) != K_PENDING) return NULL;
    OP *entry = k_entry((CV *)cv), *end = CvROOT((CV *)cv);
    if (cv != compcv || !entry || entry->op_ppaddr != PL_ppaddr[OP_MULTIPARAM] ||
        !end || end->op_ppaddr != PL_ppaddr[OP_LEAVESUB] || !k_exits(end, 0, FALSE))
        croak("Kataron: CV changed during attribute processing");
    SV **plan = AvARRAY((AV *)MgAUXSV(mg));
    bool proven = k_prove(aTHX_ (CV *)cv, entry, end, plan);
    struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    /* a -> a on the exact identity chain needs neither a hash nor a
     * category test. Perl still binds the argument and enforces arity. */
    if (aux->n_positional && !(proven && aux->n_positional == 1 && *SvPVX(plan[K_RESULT]) == '$'))
        entry->op_ppaddr = k_arguments;
    if (!proven) {
        k_exits(end, 0, TRUE);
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
 * inside the lexical -runtime scope, before Perl finalizes the sub. */
static void k_start(pTHX_ int full)
{
    PERL_UNUSED_ARG(full);
    if (!PL_compcv || PL_compcv == PL_main_cv || !PL_hintgv) return;
    HV *hints = GvHV(PL_hintgv);
    if (hints && hv_exists(hints, "Kataron/runtime", 15))
        sv_magicv2_find_or_add((SV *)PL_compcv, K_CODE);
}

static BHK k_hooks = { .bhk_flags = BHKf_bhk_start, .bhk_start = k_start };
