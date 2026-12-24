/* One entry per declaration, in execution order. Never cache an SV from
 * a particular invocation. Its pad index works at every recursion depth. */
typedef struct {
    PADOFFSET index;
    OP *mark, *intro;
} k_pad;

/* CHECK scratch space. The forward map records pending link changes.
 * The reverse map gives each observed PAD offset its one-based ordinal. */
typedef struct {
    AV *records;
    k_pad *items;
    size_t *ordinal;
    size_t size, used, limit;
} k_pad_map;

static bool k_init_pads(pTHX_ k_pad_map *map, CV *cv, SV *pads)
{
    if (!SvOK(pads)) return TRUE;
    if (TAINTING_get || !SvROK(pads) || SvTYPE(SvRV(pads)) != SVt_PVAV) return FALSE;
    map->records = (AV *)SvRV(pads);
    map->size = av_count(map->records);
    map->limit = PadlistNAMESMAX(CvPADLIST(cv)) + 1;
    if (!map->size || map->size >= map->limit) return FALSE;
    Newxz(map->items, map->size, k_pad);
    SAVEFREEPV(map->items);
    Newxz(map->ordinal, map->limit, size_t);
    SAVEFREEPV(map->ordinal);
    return TRUE;
}

static bool k_local(pTHX_ SV *shape, const k_pad_map *map, PADOFFSET index)
{
    if (index >= map->limit || !map->ordinal[index]) return FALSE;
    sv_catpvf(shape, " l%lu", (unsigned long)(map->ordinal[index] - 1));
    return TRUE;
}

/* Either a padsv_store or an operator optimized to write its own target. */
static bool k_write(pTHX_ SV *shape, const k_pad_map *map, OP *op)
{
    if ((op->op_flags & OPf_WANT) != OPf_WANT_VOID || !k_stock(op->op_next, OP_NEXTSTATE))
        return FALSE;
    sv_catpvs(shape, " set");
    if (!k_local(aTHX_ shape, map, op->op_targ)) return FALSE;
    sv_catpvs(shape, " ;");
    return TRUE;
}

/* A generated lexical guard introduces an attributes->import call in the LHS list.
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

static OP *k_assignment(pTHX_ CV *cv, OP *op, SV *shape, k_pad_map *map)
{
    if (op->op_type == OP_PADSV_STORE) {
        if (!k_stock(op, OP_PADSV_STORE) && op->op_ppaddr != k_store) return NULL;
        if (!op->op_private)
            return k_write(aTHX_ shape, map, op) ? op->op_next->op_next : NULL;
        if (op->op_private != OPpLVAL_INTRO || (op->op_flags & OPf_WANT) != OPf_WANT_VOID)
            return NULL;
    }
    if (map->used >= map->size) return NULL;
    k_pad *pad = &map->items[map->used];
    SV *record = AvARRAY(map->records)[map->used];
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
        pad->index >= map->limit || map->ordinal[pad->index]) return NULL;
    PADNAME *pn = PadlistNAMESARRAY(CvPADLIST(cv))[pad->index];
    if (!pn || !PadnamePV(pn) || PadnameOUTER(pn) || PadnameIsOUR(pn) || PadnameIsSTATE(pn) ||
        PadnameIsFIELD(pn) || PadnameLEN(pn) != SvCUR(*name) ||
        !memEQ(PadnamePV(pn), SvPVX(*name), SvCUR(*name))) return NULL;
    map->ordinal[pad->index] = ++map->used;
    sv_catpvs(shape, " ;");
    return op->op_next;
}

/* Keep the CV independent of both the incoming JSON and the caller's
 * inspection results. Metadata contains only scalar fields. */
static SV *k_pad_snapshot(pTHX_ AV *records, const k_pad *items)
{
    AV *out = newAV();
    if (records) {
        for (SSize_t i = 0; i < av_count(records); ++i) {
            HV *copy = newHVhv((HV *)SvRV(AvARRAY(records)[i]));
            if (items) hv_stores(copy, "slot", newSVuv(items[i].index));
            av_push(out, newRV_noinc((SV *)copy));
        }
    }
    return newRV_noinc((SV *)out);
}

/* The complete body has matched. Finish allocation before changing links. */
static void k_install_pads(pTHX_ SV **plan, const k_pad_map *map)
{
    SV *snapshot = sv_2mortal(k_pad_snapshot(aTHX_ map->records, map->items));
    sv_setsv(plan[K_PADS], snapshot);
    for (size_t i = 0; i < map->size; ++i) {
        const k_pad *pad = &map->items[i];
        if (pad->mark) pad->mark->op_next = pad->intro;
    }
}
