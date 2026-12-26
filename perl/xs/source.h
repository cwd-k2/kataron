/* Perl reads heredocs and POD from its line source. Stuffing the whole
 * unit into the current lexer line would bypass those reads. Replay only
 * the compiled bytes, then resume the original stream at its exact offset. */
static I32 kt_replay(pTHX_ int idx, SV *out, int limit)
{
    SV *pending = FILTER_DATA(idx);
    STRLEN length = SvCUR(pending);
    if (!length) return FILTER_READ(idx + 1, out, limit);
    char *start = SvPVX(pending);
    if (!limit) {
        const char *end = (const char *)memchr(start, '\n', length);
        if (end) length = end + 1 - start;
    } else if (limit > 0 && (STRLEN)limit < length) {
        length = limit;
    }
    sv_catpvn(out, start, length);
    sv_chop(pending, start + length);
    return SvCUR(out);
}

static bool kt_possible_marker(const char *line, STRLEN size)
{
    return (size >= 8 && memEQ(line, "__DATA__", 8) && (size == 8 || isSPACE(line[8]))) ||
           (size >= 7 && memEQ(line, "__END__", 7) && (size == 7 || isSPACE(line[7])));
}
