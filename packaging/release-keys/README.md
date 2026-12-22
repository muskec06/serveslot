# Release signing keys

Public keys (`*.pub`) whose signatures on `SHA256SUMS-linux-<arch>` are
trusted. Verify a download with:

    serveslotd verify-sums SHA256SUMS-linux-x86_64 --trust packaging/release-keys

To set up signing (done once by the project owner, on an offline machine;
the key gets the runtime scope only):

    serveslotd keygen serveslot-release --comment "Serveslot release key" --allow serveslotd
    cp serveslot-release.pub packaging/release-keys/              # and commit it
    gh secret set SERVESLOT_RELEASE_KEY < serveslot-release.key   # keep the .key offline afterwards

Until a key is here, release drafts are unsigned (the release workflow warns).
Storage, rehearsal, rotation and revocation: docs/RELEASING.md.
