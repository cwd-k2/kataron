/* Reconstruct the checker witness from the live, post-optimization ops.
 * Rust owns the operator rules. XS checks identity and never infers a type. */
static bool k_matches_proof(pTHX_ CV *cv, OP *entry, SV **plan, SV *expected, k_pad_map *map)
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
                !k_local(aTHX_ shape, map, op->op_targ)) return FALSE;
        } else if (k_stock(op, OP_PUSHMARK) || op->op_type == OP_PADSV_STORE) {
            op = k_assignment(aTHX_ cv, op, shape, map);
            if (!op) return FALSE;
            continue;
        } else {
            if (!k_stock(op, op->op_type) || op->op_type == OP_CUSTOM ||
                (op->op_flags & (OPf_MOD|OPf_REF|OPf_SPECIAL))) return FALSE;
            sv_catpvf(shape, " %s", OP_NAME(op));
            if ((PL_opargs[op->op_type] & OA_TARGLEX) && (op->op_private & OPpTARGET_MY)) {
                if (!k_write(aTHX_ shape, map, op)) return FALSE;
                op = op->op_next; /* validated nextstate */
            }
        }
        op = op->op_next;
    }
    return op == end && map->used == map->size && sv_eq(shape, expected);
}
