/* Recognize a small, closed set of executable paths after optimization.
 * Only stock ops may participate. Unknown shapes retain all checks. */
static bool k_stock(const OP *op, OPCODE code)
{
    return op && op->op_type == code && op->op_ppaddr == PL_ppaddr[code];
}

static OP *k_statement(OP *op)
{
    return k_stock(op, OP_NEXTSTATE) ? op->op_next : op;
}

static SV **k_parameter(const struct op_multiparam_aux *aux, SV **args, OP *op)
{
    if (!k_stock(op, OP_PADSV) || (op->op_private & OPpLVAL_INTRO) ||
        (op->op_flags & (OPf_MOD | OPf_REF | OPf_SPECIAL))) return NULL;
    for (size_t i = 0; i < aux->n_positional; ++i)
        if (aux->param_padix[i] == op->op_targ) return &args[i];
    return NULL;
}

static SV *k_literal(pTHX_ CV *cv, OP *op)
{
    SV *literal = cSVOPx(op)->op_sv;
#ifdef USE_ITHREADS
    if (!literal) literal = PAD_BASE_SV(CvPADLIST(cv), op->op_targ);
#endif
    return literal && SvREADONLY(literal) && !SvMAGICAL(literal) && !SvROK(literal)
        ? literal : NULL;
}

/* A single value must flow straight to the expected exit. */
static const char *k_leaf(pTHX_ CV *cv, OP *op, OP *end,
                          const struct op_multiparam_aux *aux, SV **plan)
{
    if (!op || (end ? op->op_next != end : !k_stock(op->op_next, OP_RETURN)))
        return NULL;
    SV *result = plan[K_RESULT];
    SV **arg = k_parameter(aux, plan + K_ARGS, op);
    if (arg && (sv_eq(*arg, result) || strEQ(SvPVX(result), "Any")))
        return "parameter";

    if (!k_stock(op, OP_CONST) || *SvPVX(result) == '$' ||
        (op->op_flags & (OPf_MOD | OPf_REF | OPf_SPECIAL))) return NULL;
    SV *literal = k_literal(aTHX_ cv, op);
    return literal && k_match(aTHX_ result, literal, NULL) ? "constant" : NULL;
}

static const char *k_prove(pTHX_ CV *cv, OP *entry, OP *end, SV **plan)
{
    if (SvROK(plan[K_RESULT]) || strEQ(SvPVX(plan[K_RESULT]), "Void")) return NULL;
    const struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    /* Composite validators may call user code, even after checking a pad. */
    for (size_t i = 0; i < aux->n_positional; ++i)
        if (SvROK(plan[K_ARGS+i])) return NULL;

    OP *read = k_statement(entry->op_next);
    if (!read || read->op_next == end)
        return k_leaf(aTHX_ cv, read, end, aux, plan);

    SV **condition = k_parameter(aux, plan + K_ARGS, read);
    if (!condition) return NULL;
    OP *branch = read->op_next;
    if (k_stock(branch, OP_DEFINED)) branch = branch->op_next;
    else if (*SvPVX(*condition) == '$' || strEQ(SvPVX(*condition), "Any"))
        return NULL; /* Boolean overload can run user code. */

    bool early = k_stock(branch, OP_AND) || k_stock(branch, OP_OR);
    if (!early && !k_stock(branch, OP_COND_EXPR)) return NULL;
    OP *taken = cLOGOPx(branch)->op_other;
    OP *fallthrough = branch->op_next;
    if (early) {
        /* return VALUE if/unless CONDITION; FALLBACK */
        if (!k_stock(taken, OP_PUSHMARK)) return NULL;
        taken = taken->op_next;
        fallthrough = k_statement(fallthrough);
    }
    if (!k_leaf(aTHX_ cv, taken, early ? NULL : end, aux, plan)) return NULL;
    return k_leaf(aTHX_ cv, fallthrough, end, aux, plan) ? "branches" : NULL;
}

#include "pads.h"

/* Reconstruct the checker witness from the live, post-optimization ops.
 * Rust owns the operator rules. XS checks identity and never infers a type. */
static bool k_matches_proof(pTHX_ CV *cv, OP *entry, SV **plan, SV *expected, SV *pads)
{
    const struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    SV *shape = sv_2mortal(newSVpvs(""));
    for (size_t i = 0; i <= aux->n_positional; ++i) {
        SV *type = plan[K_RESULT+i];
        if (SvROK(type)) return FALSE;
        sv_catsv(shape, type);
        sv_catpvs(shape, " ");
    }
    sv_catpvs(shape, ":");
    if (SvOK(pads) && (!SvROK(pads) || SvTYPE(SvRV(pads)) != SVt_PVAV || TAINTING_get))
        return FALSE;
    AV *locals = SvOK(pads) ? (AV *)SvRV(pads) : NULL;
    size_t n = locals ? av_count(locals) : 0;
    k_pad *map = NULL;
    if (n) {
        Newxz(map, n, k_pad);
        SAVEFREEPV(map);
    }
    size_t used = 0;
    OP *end = CvROOT(cv);
    OP *op = k_statement(entry->op_next);
    while (op && op != end && SvCUR(shape) < SvCUR(expected)) {
        SV **arg = k_parameter(aux, plan + K_ARGS, op);
        if (arg) {
            sv_catpvf(shape, " p%lu", (unsigned long)(arg - (plan + K_ARGS)));
        } else if (k_stock(op, OP_CONST)) {
            SV *v = k_literal(aTHX_ cv, op);
            if (!v || !k_plain_iv(aTHX_ v)) return FALSE;
            sv_catpvf(shape, " i%" IVdf, SvIVX(v));
        } else if (k_stock(op, OP_PADSV)) {
            if (op->op_private || (op->op_flags & (OPf_MOD|OPf_REF|OPf_SPECIAL)) ||
                !k_local(aTHX_ shape, map, used, op->op_targ)) return FALSE;
        } else if (k_stock(op, OP_PUSHMARK) || op->op_type == OP_PADSV_STORE) {
            if (!n) return FALSE;
            op = k_assignment(aTHX_ cv, op, shape, map, &used, locals);
            if (!op) return FALSE;
            continue;
        } else {
            if (!k_stock(op, op->op_type) || op->op_type == OP_CUSTOM ||
                (op->op_flags & (OPf_MOD|OPf_REF|OPf_SPECIAL))) return FALSE;
            sv_catpvf(shape, " %s", OP_NAME(op));
            if ((PL_opargs[op->op_type] & OA_TARGLEX) && (op->op_private & OPpTARGET_MY)) {
                if (!k_write(aTHX_ shape, map, used, op)) return FALSE;
                op = op->op_next; /* validated nextstate */
            }
        }
        op = op->op_next;
    }
    if (op != end || used != n || !sv_eq(shape, expected)) return FALSE;
    if (n) k_install_pads(aTHX_ plan, map, locals);
    return TRUE;
}
