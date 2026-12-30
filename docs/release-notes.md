# Unreleased

Sparse disk exports now use [bundle format v2](bundle-format.md).
Older versions of anclav cannot open these files. For a v1 archive,
use `--legacy-format` with `--with-disk` or select "Use v1 for older
versions of anclav" in Desktop. Existing v1 archives still import.
