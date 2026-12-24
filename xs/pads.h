/* One entry per declaration, in execution order. Never cache an SV from
 * a particular invocation. Its pad index works at every recursion depth. */
typedef struct {
    PADOFFSET index;
    OP *mark, *intro;
} k_pad;

static bool k_local(pTHX_ SV *shape, k_pad *map, size_t used, PADOFFSET index)
{
    for (size_t i = 0; i < used; ++i) {
        if (map[i].index != index) continue;
        sv_catpvf(shape, " l%lu", (unsigned long)i);
        return TRUE;
    }
    return FALSE;
}

/* Either a padsv_store or an operator optimized to write its own target. */
static bool k_write(pTHX_ SV *shape, k_pad *map, size_t used, OP *op)
{
    if ((op->op_flags & OPf_WANT) != OPf_WANT_VOID || !k_stock(op->op_next, OP_NEXTSTATE))
        return FALSE;
    sv_catpvs(shape, " set");
    if (!k_local(aTHX_ shape, map, used, op->op_targ)) return FALSE;
    sv_catpvs(shape, " ;");
    return TRUE;
}

/* my $x :T(...) introduces an attributes->import call in the LHS list.
 * Match the whole sequence, including both references to the same pad.
 * Keep the outer mark, lexical introduction, list and assignment intact. */
static OP *k_attribute(pTHX_ CV *cv, OP *mark, k_pad *pad, SV *shape)
{
    static const OPCODE seq[] = { OP_PUSHMARK, OP_CONST, OP_CONST, OP_PADSV,
        OP_SREFGEN, OP_CONST, OP_METHOD_NAMED, OP_ENTERSUB, OP_PADSV, OP_LIST, OP_SASSIGN };
    OP *op = mark->op_next;
    OP *ops[C_ARRAY_LENGTH(seq)];
    for (size_t i = 0; i < C_ARRAY_LENGTH(seq); i++) {
        if (!k_stock(op, seq[i])) return NULL;
        ops[i] = op;
        op = op->op_next;
    }
    SV *module = k_literal(aTHX_ cv, ops[1]);
    SV *pkg = k_literal(aTHX_ cv, ops[2]);
    SV *attr = k_literal(aTHX_ cv, ops[5]);
    SV *method = cMETHOPx(ops[6])->op_u.op_meth_sv;
#ifdef USE_ITHREADS
    if (!method) method = PAD_BASE_SV(CvPADLIST(cv), ops[6]->op_targ);
#endif
    if (!module || !SvPOK(module) || !strEQ(SvPVX(module), "attributes") ||
        !pkg || !SvPOK(pkg) || !CvSTASH(cv) || !HvNAME(CvSTASH(cv)) ||
        !strEQ(SvPVX(pkg), HvNAME(CvSTASH(cv))) ||
        !method || !SvPOK(method) || !strEQ(SvPVX(method), "import") ||
        !attr || !SvPOK(attr) || ops[3]->op_targ != ops[8]->op_targ ||
        ops[8]->op_private != OPpLVAL_INTRO ||
        (ops[10]->op_flags & OPf_WANT) != OPf_WANT_VOID) return NULL;
    pad->mark = mark;
    pad->intro = ops[8];
    pad->index = ops[8]->op_targ;
    sv_catsv(shape, attr);
    return op;
}

static OP *k_assignment(pTHX_ CV *cv, OP *op, SV *shape, k_pad *map,
                        size_t *used, AV *locals)
{
    if (op->op_type == OP_PADSV_STORE) {
        if (!k_stock(op, OP_PADSV_STORE) && op->op_ppaddr != k_store) return NULL;
        if (!op->op_private)
            return k_write(aTHX_ shape, map, *used, op) ? op->op_next->op_next : NULL;
        if (op->op_private != OPpLVAL_INTRO || (op->op_flags & OPf_WANT) != OPf_WANT_VOID)
            return NULL;
    }
    if (*used >= av_count(locals)) return NULL;
    k_pad *pad = &map[*used];
    SV *record = AvARRAY(locals)[*used];
    if (!record || !SvROK(record) || SvTYPE(SvRV(record)) != SVt_PVHV) return NULL;
    SV **name = hv_fetchs((HV *)SvRV(record), "name", 0);
    if (!name || !SvPOK(*name) || SvCUR(*name) < 2 || *SvPVX(*name) != '$') return NULL;
    sv_catpvs(shape, " my ");
    sv_catsv(shape, *name);
    sv_catpvs(shape, " ");
    if (op->op_type == OP_PUSHMARK) {
        op = k_attribute(aTHX_ cv, op, pad, shape);
    } else {
        pad->index = op->op_targ;
        sv_catpvs(shape, "-");
        op = op->op_next;
    }
    if (!k_stock(op, OP_NEXTSTATE) || !pad->index ||
        pad->index > PadlistNAMESMAX(CvPADLIST(cv))) return NULL;
    PADNAME *pn = PadlistNAMESARRAY(CvPADLIST(cv))[pad->index];
    if (!pn || !PadnamePV(pn) || PadnameOUTER(pn) || PadnameIsOUR(pn) || PadnameIsSTATE(pn) ||
        PadnameIsFIELD(pn) || PadnameLEN(pn) != SvCUR(*name) ||
        !memEQ(PadnamePV(pn), SvPVX(*name), SvCUR(*name))) return NULL;
    ++*used;
    sv_catpvs(shape, " ;");
    return op->op_next;
}

/* Publish only after the final read and every store matched. Leave the
 * structural tree owned by Perl, changing only local execution links. */
static void k_install_pads(pTHX_ SV **plan, k_pad *map, AV *locals)
{
    for (SSize_t i = 0; i < av_count(locals); ++i) {
        HV *record = (HV *)SvRV(AvARRAY(locals)[i]);
        hv_stores(record, "slot", newSVuv(map[i].index));
    }
    sv_setrv_inc(plan[K_PADS], (SV *)locals);
    for (SSize_t i = 0; i < av_count(locals); ++i)
        if (map[i].mark) map[i].mark->op_next = map[i].intro;
}
