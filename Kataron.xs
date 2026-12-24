#include "EXTERN.h"
#include "perl.h"
#include "XSUB.h"
#include "xs/value.h"
#include "xs/contracts.h"
#include "xs/code.h"
#include "xs/optree.h"

MODULE = Kataron PACKAGE = Kataron::Magic
PROTOTYPES: DISABLE

BOOT:
    Perl_blockhook_register(aTHX_ &k_hooks);

SV *
_scalar_factory(SV *name, SV *operation)
    CODE:
        const char *kind = SvPV_nolen(operation);
        if (!strEQ(kind, "Int") && !strEQ(kind, "Str") && !strEQ(kind, "unwrap"))
            croak("Kataron: invalid scalar constructor operation");
        CV *handler = newXS(NULL, k_scalar_factory, __FILE__);
        MAGIC *mg = sv_magicv2_add((SV *)handler, K_FACTORY, 0, newSVsv(name));
        MgPRIV(mg) = *kind;
        RETVAL = newRV_noinc((SV *)handler);
    OUTPUT:
        RETVAL

SV *
_brand(SV *value)
    CODE:
        SV *name = k_brand(aTHX_ value);
        if (!name) XSRETURN_UNDEF;
        RETVAL = newSVsv(name);
    OUTPUT:
        RETVAL

bool
_prepare(SV *ref, SV *name, SV *params, SV *result, ...)
    CODE:
        if (!SvROK(ref) || SvTYPE(SvRV(ref)) != SVt_PVCV)
            croak("Kataron: expected a code reference");
        PERL_UNUSED_VAR(result); /* first element of the contiguous type vector */
        RETVAL = k_prepare(aTHX_ (CV *)SvRV(ref), name, params, &ST(3), items - 4);
    OUTPUT:
        RETVAL

bool
native(SV *ref)
    CODE:
        RETVAL = k_installed(aTHX_ ref) != NULL;
    OUTPUT:
        RETVAL

bool
_apply_proof(SV *ref, SV *name, SV *shape, SV *pads = &PL_sv_undef)
    CODE:
        RETVAL = k_apply_proof(aTHX_ ref, name, shape, pads);
    OUTPUT:
        RETVAL

SV *
_category(SV *value)
    CODE:
        RETVAL = newSV(0);
        k_category(aTHX_ RETVAL, value);
    OUTPUT:
        RETVAL

bool
_primitive(SV *type, SV *value)
    CODE:
        RETVAL = k_accepts(aTHX_ SvPV_nolen(type), value);
    OUTPUT:
        RETVAL

SV *
elision(SV *ref)
    CODE:
        SV **plan = k_installed(aTHX_ ref);
        if (!plan || !SvOK(plan[K_PROOF])) XSRETURN_UNDEF;
        RETVAL = newSVsv(plan[K_PROOF]);
    OUTPUT:
        RETVAL

SV *
pads(SV *ref)
    CODE:
        SV **plan = k_installed(aTHX_ ref);
        AV *records = plan && SvROK(plan[K_PADS]) ? (AV *)SvRV(plan[K_PADS]) : NULL;
        RETVAL = k_pad_snapshot(aTHX_ records, NULL);
    OUTPUT:
        RETVAL

SV *
_optree(SV *ref)
    CODE:
        if (!SvROK(ref) || SvTYPE(SvRV(ref)) != SVt_PVCV) XSRETURN_UNDEF;
        AV *out = newAV();
        if (!k_export_cv(aTHX_ (CV *)SvRV(ref), out)) {
            SvREFCNT_dec(out);
            XSRETURN_UNDEF;
        }
        RETVAL = newRV_noinc((SV *)out);
    OUTPUT:
        RETVAL
