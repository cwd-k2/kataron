#include "EXTERN.h"
#include "perl.h"
#include "XSUB.h"
#include "xs/keywords.h"
#include "xs/source.h"
#ifdef KATARON_MAGIC
#include "xs/magic/contract.h"
#include "xs/magic/value.h"
#include "xs/magic/contracts.h"
#include "xs/magic/code.h"
#include "xs/magic/optree.h"
#endif

MODULE = Kataron PACKAGE = Kataron
PROTOTYPES: DISABLE

BOOT:
    wrap_keyword_plugin(kt_keyword, &kt_next);
#ifdef KATARON_MAGIC
    Perl_blockhook_register(aTHX_ &k_hooks);
#endif

INCLUDE: xs/source.xsi

#ifdef KATARON_MAGIC

INCLUDE: xs/magic.xsi

#endif
