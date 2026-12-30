# Restoring a disk snapshot

For a plain disk, anclav compares the snapshot file's logical length
with the length it recorded at creation. Growing the working disk later
does not invalidate the snapshot. Restoring it returns the disk to its
earlier size.

The length check detects truncation and growth. It cannot detect a
changed byte or a hole inside a file of the expected length. Keep an
independent backup of important data.

Older snapshots lack a recorded length. Before replacing a nonempty
disk with one of these snapshots, anclav requires a backup of the current
disk. If the profile has reached its snapshot limit, restore stops before
replacing the disk. Export a separate copy before removing a snapshot
to free a slot.
