/* Compile once per CV. No global CV table or per-invocation plan objects. */
static const struct CodeMagicFunctions k_code;
#define K_CODE ((const struct MagicFunctions *)&k_code)
enum { K_SAFE = 1, K_PENDING, K_INSTALLED };

/* Skip non-local exits. A return op can unwind multiple scopes without
 * dispatching leavesub. Bound recursion even on adversarially deep input. */
static bool k_single_exit(const OP *op, unsigned depth)
{
    /* A substitution can contain a replacement tree outside op_first. */
    if (!op || depth > 96 || op->op_type == OP_RETURN ||
        op->op_type == OP_GOTO || op->op_type == OP_SUBST)
        return FALSE;
    if (op->op_flags & OPf_KIDS) {
        for (const OP *kid = cUNOPx(op)->op_first; kid; kid = OpSIBLING(kid))
            if (!k_single_exit(kid, depth + 1)) return FALSE;
    }
    return TRUE;
}

static OP *k_pre(pTHX_ SV *cv, OP *body, MAGIC *mg)
{
    PERL_UNUSED_ARG(cv);
    if (k_single_exit(body, 0)) MgPRIV(mg) = K_SAFE;
    return body;
}

/* The Perl attribute handler runs between pre_newcv and post_newcv. At
 * that point the optimizer has selected the real signature instruction. */
static OP *k_entry(CV *cv)
{
    OP *op = CvSTART(cv);
    if (op && op->op_type == OP_NEXTSTATE) op = op->op_next;
    return op && op->op_type == OP_MULTIPARAM ? op : NULL;
}

static bool k_prepare(pTHX_ CV *cv, SV *name, SV **types, size_t n)
{
    MAGIC *mg = sv_magicv2_find_by_funcs((SV *)cv, K_CODE);
    if (!mg || MgPRIV(mg) != K_SAFE || cv != PL_compcv ||
        CvLVALUE(cv) || CvISXSUB(cv) || !SvPOK(name)) return FALSE;
    for (size_t i = 0; i <= n; ++i)
        if (!SvPOK(types[i]) || !SvCUR(types[i])) return FALSE;
    OP *entry = k_entry(cv), *end = CvROOT(cv);
    if (!entry || entry->op_ppaddr != PL_ppaddr[OP_MULTIPARAM] ||
        !end || end->op_type != OP_LEAVESUB || end->op_ppaddr != PL_ppaddr[OP_LEAVESUB])
        return FALSE;
    struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    if (aux->n_named || aux->slurpy || aux->n_positional != n || aux->min_args != n)
        return FALSE;
    for (size_t i = 0; i < n; ++i)
        if (!aux->param_padix[i]) return FALSE;
    /* [fully qualified name, result, parameter 1, ...] */
    AV *plan = newAV();
    av_push(plan, newSVsv(name));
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

static const char *k_label(SV *type)
{
    return *SvPVX(type) == '#' ? "named" : SvPVX(type);
}

static OP *k_arguments(pTHX)
{
    /* Let Perl enforce arity and bind (including a tied FETCH) exactly once. */
    struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(PL_op)->op_aux;
    OP *next = PL_ppaddr[OP_MULTIPARAM](aTHX);
    SV **plan = k_plan(aTHX_ CX_CUR());
    for (size_t i = 0; i < aux->n_positional; ++i) {
        SV *type = plan[i+2];
        if (!k_accepts(aTHX_ SvPVX(type), PAD_SVl(aux->param_padix[i])))
            croak("Kataron: %s argument %lu expected %s\n",
                  SvPVX(plan[0]), (unsigned long)i+1, k_label(type));
    }
    return next;
}

static OP *k_result(pTHX)
{
    PERL_CONTEXT *cx = CX_CUR();
    if (cx->blk_gimme != G_VOID) {
        SV **plan = k_plan(aTHX_ cx);
        SSize_t count = PL_stack_sp - PL_stack_base - cx->blk_oldsp;
        if (cx->blk_gimme == G_LIST && count != 1)
            croak("Kataron: %s expected one result\n", SvPVX(plan[0]));
        SV *value = count ? *PL_stack_sp : &PL_sv_undef;
        /* Materialize a tied result once. Validating FETCH and letting
         * leavesub fetch it again could return a different value. */
        if (count && SvGMAGICAL(value) && !sv_magicv2_find_by_funcs(value, K_VALUE)) {
            value = newSVsv(value);
            rpp_replace_1_1_norc(value);
        }
        if (!k_accepts(aTHX_ SvPVX(plan[1]), value))
            croak("Kataron: %s return expected %s\n", SvPVX(plan[0]), k_label(plan[1]));
    }
    return PL_ppaddr[OP_LEAVESUB](aTHX);
}

static MAGIC *k_post(pTHX_ SV *cv, SV *compcv, MAGIC *mg)
{
    if (MgPRIV(mg) != K_PENDING) return NULL;
    OP *entry = k_entry((CV *)cv), *end = CvROOT((CV *)cv);
    if (cv != compcv || !entry || entry->op_ppaddr != PL_ppaddr[OP_MULTIPARAM] ||
        !end || end->op_ppaddr != PL_ppaddr[OP_LEAVESUB])
        croak("Kataron: CV changed during attribute processing");
    entry->op_ppaddr = k_arguments;
    end->op_ppaddr = k_result;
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
