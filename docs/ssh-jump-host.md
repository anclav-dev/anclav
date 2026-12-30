# Use a jump host for an SSH exit

A jump host lets anclav reach an SSH exit that only accepts connections
from a bastion. The bastion and the exit each have their own login,
private key and server fingerprint.

## CLI

For a profile named `work`, connect as `ops` on the exit and as `alice`
on the bastion.

```sh
anclav set work \
  --exit ssh://ops@exit.example.org:22 \
  --ssh-key "$HOME/.ssh/exit key" \
  --ssh-jump ssh://alice@gateway.example.org:2222 \
  --ssh-jump-key "$HOME/.ssh/gateway key"
```

Verify both fingerprints with the server administrator before accepting
them. If the bastion key needs a passphrase, use
`--ssh-jump-passphrase-file` with a file readable only by your account.
To switch back to a direct connection, set the SSH exit again without
the jump options.

## Desktop

Open the profile's SSH exit settings. Enter the destination and its key.
Turn on "SSH jump host" and enter the bastion's address, port, user and
key. Check each fingerprint against the corresponding server and save.
Edit the same fields to replace the bastion. Turn the switch off and
save to connect directly.

If the bastion goes offline, anclav retries through it. It never tries
the destination directly while the jump host is configured.

## Upgrade

Update Desktop and the CLI together. The first write upgrades the data
directory to format 3. Format 2 clients refuse writes after the upgrade.
Forcing a downgrade can discard the bastion key and passphrase.
Existing direct SSH exits need no jump host.

The VM control protocol changes from 22 to 23. A running VM keeps its
old monitor until it stops. Save your work before restarting the VM
to use the new protocol.
