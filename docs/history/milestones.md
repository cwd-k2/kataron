# Standalone analysis milestones

This page records results for specific revisions. The [current status](../current/status.md) and [current audit](../audit/perl-corpus.md) describe the working tree.

| Revision | Scope and evidence |
| --- | --- |
| [fdd7cd7](https://github.com/cwd-k2/kataron/commit/fdd7cd779c8af83b8433031ce47799977c645784) | The nine-distribution run retained 46 errors. Rechecking the expanded 18-distribution sample with this binary gave 73 errors and 22,022 hints. |
| [c6a917a](https://github.com/cwd-k2/kataron/commit/c6a917a55704fd30db933faec52b05a29a5154f3) | The 18-distribution run retained 14 errors and 21,663 hints on raw source. The extended ledger records new findings and rechecks previous ones. |
| [405786e](https://github.com/cwd-k2/kataron/commit/405786ea9dda1325c418ef116303c5a3db390af1) | The 18-distribution acceptance suite retained 20 errors and 20,504 hints. The four additional distributions had 34 errors and 2,015 hints. |
| [d496e55](https://github.com/cwd-k2/kataron/commit/d496e557f8d2acd5733c5797e57f3fbf109a151f) | The 18-distribution suite had 22 errors and 20,041 hints. The separate survey had 29 errors and 1,934 hints. |
| [b15c481](https://github.com/cwd-k2/kataron/commit/b15c48124a5144d9ef17f109966440eab1916495) | The 18-distribution suite had 28 errors and 20,023 hints. The separate survey had 31 errors and 1,899 hints. |

Compare counts only for the same inputs and options. Additional modeled failure paths can increase the number of findings.
