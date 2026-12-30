# Profile bundles

This release reads v1 and v2. Export uses v2 when the disk occupies fewer
bytes than its logical length. All other exports use v1. A nearly full disk
can produce a larger v2 archive because each block has its own gzip stream.

Older clients reject v2. To share a disk with a v1 client, run
`anclav export work work.anclav --with-disk --legacy-format` or select
"Use v1 for older versions of anclav" in Desktop. Check the recipient's
disk limit first. Legacy mode preserves the full logical size. A 100 GiB
disk still exceeds a 64 GiB limit even if the archive fits on a USB drive.

## Disk encoding

The 80-byte header stores the little-endian version at bytes 8 and 9.
The manifest repeats the version and gives the logical disk length in
`disk_logical_bytes`. The authenticated stream contains the manifest,
profile, optional secrets, optional disk and an end marker of zero.

Version 1 stores the disk as one gzip entry. Version 2 starts with the disk
tag 4. Read a little-endian u64 offset. If it equals the logical length,
the disk is complete. Otherwise read one framed entry and repeat.

Each offset must be a multiple of 1 MiB and must follow the preceding
block without overlap. Each entry starts with tag 4, compression byte 1
and the uncompressed length as a little-endian u64. Each gzip frame
has a little-endian u32 byte count of at most 65536. A zero count ends
the compressed stream. A 32-byte SHA-256 digest covers the original bytes.

Each block expands to 1 MiB or the bytes left before the end of the disk,
whichever is smaller. Gaps read as zeros. Set the output length even if
the last block is absent. A disk of zeros needs only tag 4 and its length.
