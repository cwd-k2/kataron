/* Generated from perl/contract.json by kataron-dev contract. Do not edit. */
#define K_CONTRACT_ABI "1-0a9cd6f6c3ea129ecf17640d411b33daac28ba787903822cfeada6c4a2474942"
#define K_TAG_ANY "Any"
#define K_TAG_INT "Int"
#define K_TAG_NUM "Num"
#define K_TAG_STR "Str"
#define K_TAG_BOOL "Bool"
#define K_TAG_UNDEF "Undef"
#define K_TAG_NEVER "Never"
#define K_TAG_VOID "Void"
#define K_TAG_CODE "CODE"
#define K_TAG_APPLY "apply"
#define K_TAG_ARRAY "array"
#define K_TAG_HASH "hash"
#define K_TAG_INTERSECTION "intersection"
#define K_TAG_NAMED "named"
#define K_TAG_RECORD "record"
#define K_TAG_RECURSIVE "recursive"
#define K_TAG_REFINED "refined"
#define K_TAG_SCALAR "scalar"
#define K_TAG_TUPLE "tuple"
#define K_TAG_TUPLE_REF "tuple_ref"
#define K_TAG_UNION "union"
#define K_TAG_VAR "var"
#define K_TAG_VARIANT "variant"
static bool k_atom(const char *s) {
    return strEQ(s, K_TAG_ANY) ||
           strEQ(s, K_TAG_INT) ||
           strEQ(s, K_TAG_NUM) ||
           strEQ(s, K_TAG_STR) ||
           strEQ(s, K_TAG_BOOL) ||
           strEQ(s, K_TAG_UNDEF) ||
           strEQ(s, K_TAG_NEVER) ||
           strEQ(s, K_TAG_VOID);
}
static bool k_source_shape(const char *tag, SSize_t n) {
    if (strEQ(tag, K_TAG_CODE)) return n == 3;
    if (strEQ(tag, K_TAG_APPLY)) return n == 3;
    if (strEQ(tag, K_TAG_ARRAY)) return n == 2;
    if (strEQ(tag, K_TAG_HASH)) return n == 2;
    if (strEQ(tag, K_TAG_INTERSECTION)) return n >= 2;
    if (strEQ(tag, K_TAG_NAMED)) return n == 2;
    if (strEQ(tag, K_TAG_RECORD)) return n == 3 || n == 2;
    if (strEQ(tag, K_TAG_RECURSIVE)) return n == 2;
    if (strEQ(tag, K_TAG_REFINED)) return n == 4;
    if (strEQ(tag, K_TAG_SCALAR)) return n == 2;
    if (strEQ(tag, K_TAG_TUPLE)) return n == 2;
    if (strEQ(tag, K_TAG_TUPLE_REF)) return n == 2;
    if (strEQ(tag, K_TAG_UNION)) return n >= 2;
    if (strEQ(tag, K_TAG_VAR)) return n == 2;
    if (strEQ(tag, K_TAG_VARIANT)) return n == 4;
    return FALSE;
}
enum { K_NODE_TAG, K_NODE_SOURCE, K_NODE_PAYLOAD };
enum { K_ARRAY_ITEM, K_ARRAY_WIDTH };
enum { K_RECORD_KEY, K_RECORD_OPTIONAL, K_RECORD_VALUE, K_RECORD_WIDTH };
enum { K_REFINED_LABEL, K_REFINED_WIDTH };
enum { K_UNION_MEMBER, K_UNION_WIDTH };
static bool k_requires_wrapper(unsigned op) {
    return op == OP_PUSHDEFER ||
           op == OP_GOTO ||
           op == OP_SUBST ||
           op == OP_ENTERTRYCATCH;
}
static const char *const k_brand_types[] = { K_TAG_INT, K_TAG_STR };
/* Zero selects unwrap. Constructor IDs index this private table from one. */
static unsigned k_brand_index(const char *kind) {
    for (unsigned i = 0; i < C_ARRAY_LENGTH(k_brand_types); ++i)
        if (strEQ(kind, k_brand_types[i])) return i + 1;
    return 0;
}
