# Proposal: keep a stopped VM off when an SSH client reconnects

An editor can retry its SSH connection as soon as I shut down a local VM.
Each new connection through `anclav proxy` can start the VM again. I want
to keep the SSH host entry so I can reconnect after I start the VM myself.

The journal says "Machine started from the command line". It shows the
same message for any start it detects outside the app. I can't tell
whether someone ran a command or an editor retried its connection.

## Proposed behavior

Add a "Don't start the VM on SSH connection" switch next to "Add Host
entries" in the SSH settings. Leave it off by default.

With the switch on, an SSH connection to a stopped local VM should fail
with a message that the VM is off. A retry during shutdown should leave
the VM off. SSH should still work once I start the VM.

When an SSH connection does start the VM, the journal should say
"SSH connection started the machine". If the source is unknown, it
should say "Machine started".
