# Vendored TinyCC test fixtures

`tests/tests2/` and `tests/pp/` are copied unmodified from the
[TinyCC](https://repo.or.cz/tinycc.git) source tree (LGPL-2.0-or-later, see
`../COPYING`). The compatibility suites in `crates/tinycc/src/lib.rs` and
`crates/tinycc/src/preprocessor.rs` compile these programs and compare their
output against the upstream `.expect` goldens.
