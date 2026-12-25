/* Structural, read-only export at CHECK. The op_next chain describes one
 * execution path. Follow children instead so both arms reach the checker.
 * Each postorder record carries its arity. Never expose live SVs to Perl. */
static AV *k_emit_op(AV *stream, const char *name, UV arity)
{
    AV *record = newAV();
    av_push(stream, newRV_noinc((SV *)record));
    av_push(record, newSVpv(name, 0));
    av_push(record, newSVuv(arity));
    return record;
}

static bool k_emit_pad(CV *cv, AV *stream, const char *name, PADOFFSET slot, SV *attr)
{
    if (!slot || slot > PadlistNAMESMAX(CvPADLIST(cv))) return FALSE;
    PADNAME *pn = PadlistNAMESARRAY(CvPADLIST(cv))[slot];
    if (!pn || !PadnamePV(pn) || PadnameLEN(pn) < 2 || *PadnamePV(pn) != '$' ||
        PadnameOUTER(pn) || PadnameIsOUR(pn) || PadnameIsSTATE(pn) || PadnameIsFIELD(pn))
        return FALSE;
    AV *row = k_emit_op(stream, name, 0);
    av_push(row, newSVpvn(PadnamePV(pn), PadnameLEN(pn)));
    av_push(row, newSVuv(slot));
    if (attr) av_push(row, newSVsv(attr));
    return TRUE;
}

static bool k_export_tree(pTHX_ CV *cv, AV *out, OP *op, unsigned depth)
{
    if (!op || depth > 96) return FALSE;
    OP *kid = op->op_flags & OPf_KIDS ? cUNOPx(op)->op_first : NULL;
    const char *name = OP_NAME(op);
    bool store = FALSE;
    GV *callee = NULL;
    switch (op->op_type) {
    case OP_NULL:
        return kid && !OpSIBLING(kid) && k_export_tree(aTHX_ cv, out, kid, depth+1);
    case OP_PADSV:
        return !op->op_private && k_emit_pad(cv, out, "padsv", op->op_targ, NULL);
    case OP_CONST: {
        SV *v = k_literal(aTHX_ cv, op);
        if (!v && (op->op_private & OPpCONST_BARE)) {
            /* Bare hash keys may use a shared, writable constant pad.
             * Copy the key as data only. Never use it as a proof. */
            v = cSVOPx(op)->op_sv;
#ifdef USE_ITHREADS
            if (!v) v = PAD_BASE_SV(CvPADLIST(cv), op->op_targ);
#endif
            if (!v || SvMAGICAL(v) || SvROK(v) || !SvPOK(v)) return FALSE;
            av_push(k_emit_op(out, "string", 0), newSVpvn(SvPVX(v), SvCUR(v)));
            return TRUE;
        }
        if (!v) return FALSE;
        if (k_plain_iv(aTHX_ v))
            av_push(k_emit_op(out, name, 0), newSVpvf("%" IVdf, SvIVX(v)));
        else if (SvIsBOOL(v))
            k_emit_op(out, SvTRUE(v) ? "true" : "false", 0);
        else if (SvPOK(v) && !SvIOK(v) && !SvNOK(v))
            av_push(k_emit_op(out, "string", 0), newSVsv(v));
        else return FALSE;
        return TRUE;
    }
    case OP_SASSIGN: {
        OP *lhs = kid ? OpSIBLING(kid) : NULL;
        if (!k_stock(lhs, OP_LIST) || !(lhs->op_flags & OPf_KIDS)) return FALSE;
        OP *mark = cLISTOPx(lhs)->op_first;
        k_pad pad = {0};
        SV *attr = sv_2mortal(newSVpvs(""));
        if (!k_stock(mark, OP_PUSHMARK) || !k_attribute(aTHX_ cv, mark, &pad, attr) ||
            pad.intro->op_next != lhs || lhs->op_next != op ||
            !k_emit_pad(cv, out, "my", pad.index, attr)) return FALSE;
        store = TRUE;
        break;
    }
    case OP_PADSV_STORE:
        if ((op->op_private & ~OPpLVAL_INTRO) ||
            !k_emit_pad(cv, out, op->op_private ? "my" : "padsv", op->op_targ, NULL))
            return FALSE;
        store = TRUE;
        break;
    case OP_LINESEQ: case OP_SCOPE: case OP_LEAVE:
        name = "block";
        break;
    case OP_ENTERSUB:
        /* A direct sub call has a list ending in a nulled rv2cv(gv).
         * Resolve the GV through this CV's constant pad, never PL_curpad. */
        if (!kid || kid->op_type != OP_NULL || kid->op_targ != OP_LIST ||
            !(kid->op_flags & OPf_KIDS) || OpSIBLING(kid)) return FALSE;
        kid = cUNOPx(kid)->op_first;
        break;
    case OP_ANONLIST: case OP_ANONHASH:
    case OP_RETURN: case OP_COND_EXPR: case OP_AND: case OP_OR: case OP_DOR:
        break;
    case OP_UNDEF: case OP_DEFINED: case OP_LENGTH: case OP_NOT: case OP_NEGATE:
    case OP_UC: case OP_LC: case OP_INT: case OP_SQRT: case OP_ORD: case OP_REF:
    case OP_ADD: case OP_SUBTRACT: case OP_MULTIPLY: case OP_DIVIDE:
    case OP_MODULO: case OP_POW: case OP_LT: case OP_LE: case OP_GT: case OP_GE:
    case OP_EQ: case OP_NE: case OP_SLT: case OP_SLE: case OP_SGT: case OP_SGE:
    case OP_SEQ: case OP_SNE:
        if ((PL_opargs[op->op_type] & OA_TARGLEX) && (op->op_private & OPpTARGET_MY)) {
            if (!k_emit_pad(cv, out, "padsv", op->op_targ, NULL)) return FALSE;
            store = TRUE;
        }
        break;
    default: return FALSE;
    }
    UV arity = 0;
    for (; kid; kid = OpSIBLING(kid)) {
        if (kid->op_type == OP_NEXTSTATE || kid->op_type == OP_PUSHMARK ||
            kid->op_type == OP_ENTER || (kid->op_type == OP_NULL &&
             (kid->op_targ == OP_NEXTSTATE || (depth == 0 && kid->op_targ == OP_ARGCHECK))))
            continue;
        if (op->op_type == OP_ENTERSUB && !OpSIBLING(kid)) {
            if (kid->op_type != OP_NULL || kid->op_targ != OP_RV2CV ||
                !(kid->op_flags & OPf_KIDS)) return FALSE;
            OP *gv = cUNOPx(kid)->op_first;
            if (!k_stock(gv, OP_GV) || OpSIBLING(gv)) return FALSE;
#ifdef USE_ITHREADS
            SV *value = PAD_BASE_SV(CvPADLIST(cv), cPADOPx(gv)->op_padix);
            callee = (GV *)value;
#else
            callee = cGVOPx_gv(gv);
#endif
            if (!callee || !isGV_with_GP(callee) || GvSTASH(callee) != CvSTASH(cv))
                return FALSE;
            break;
        }
        if (!k_export_tree(aTHX_ cv, out, kid, depth+1)) return FALSE;
        arity++;
        if (op->op_type == OP_PADSV_STORE || op->op_type == OP_SASSIGN) break;
    }
    if (op->op_type == OP_ENTERSUB) {
        if (!callee) return FALSE;
        av_push(k_emit_op(out, name, arity), newSVpvn(GvNAME(callee), GvNAMELEN(callee)));
        return TRUE;
    }
    if (op->op_type != OP_PADSV_STORE && op->op_type != OP_SASSIGN)
        k_emit_op(out, name, arity);
    if (store) k_emit_op(out, "assign", 2);
    return TRUE;
}

static bool k_export_cv(pTHX_ CV *cv, AV *out)
{
    if (CvISXSUB(cv) || !CvPADLIST(cv) || !CvROOT(cv) ||
        CvROOT(cv)->op_type != OP_LEAVESUB || !(CvROOT(cv)->op_flags & OPf_KIDS))
        return FALSE;
    OP *entry = k_statement(CvSTART(cv));
    if (!entry || entry->op_type != OP_MULTIPARAM) return FALSE;
    const struct op_multiparam_aux *aux = (struct op_multiparam_aux *)cUNOP_AUXx(entry)->op_aux;
    if (aux->n_named || aux->slurpy || aux->min_args != aux->n_positional) return FALSE;
    for (size_t i = 0; i < aux->n_positional; ++i)
        if (!k_emit_pad(cv, out, "param", aux->param_padix[i], NULL)) return FALSE;
    return k_export_tree(aTHX_ cv, out, cUNOPx(CvROOT(cv))->op_first, 0);
}
