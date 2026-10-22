These small RAR files come from the unrar.rs test suite
(https://github.com/muja/unrar.rs, MIT/Apache-2.0) and are used only to test RAR extraction.
Passwords: crypted.rar = "unrar", comment-hpw-password.rar = "password".

`legacy/` holds the ARJ, LZH and CAB fixtures of `tests/legacy.rs`. The
`*.arj`, `*.lzh` and `*.cab` files at its top were made with ARJ32 3.10, jLHA
and gcab from the tree the test builds (`make_fixtures` rebuilds them).
`legacy/libmspack/` comes from the libmspack test suite
(https://github.com/kyz/libmspack, LGPL-2.1, commit 55d5019): sample, damaged
and malicious cabinets, used only as test data.
