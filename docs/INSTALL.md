# Installing Serveslot on Linux

Packages exist for x86_64 and aarch64 Linux with glibc 2.36 or newer:
Debian 12+, Ubuntu 23.04+, Fedora 37+, RHEL/AlmaLinux/Rocky 10. Older
systems (Ubuntu 22.04, RHEL 9) build from source (`docs/SERVER.md`).
macOS and Windows packages are not made yet; build those from source.

The blocks marked for checking below are run by
`scripts/install_doc_check.sh` as root in clean Debian, Ubuntu, Fedora and
AlmaLinux containers on every CI run, so they work as written; the ones
that start the service run in Ubuntu and Fedora containers booted with
systemd (`scripts/quickstart_smoke.py`).

## 1. Download and check

From the release page, download the package for your system and the
`SHA256SUMS-linux-<arch>` file (plus `.sig` if present) into one folder,
and work in that folder.

<!-- install-check all -->
```sh
sha256sum -c --ignore-missing SHA256SUMS-linux-$(uname -m)
```

If you already run a trusted `serveslotd` and have the release public key
(`packaging/release-keys/`), also check the signature:

```sh
serveslotd verify-sums SHA256SUMS-linux-$(uname -m) --trust <folder with the release .pub>
```

## 2. Install

Debian and Ubuntu:

<!-- install-check deb -->
```sh
sudo apt-get install -y ./serveslot_*.deb
```

Fedora and the RHEL family:

<!-- install-check rpm -->
```sh
sudo dnf install -y ./serveslot-*.rpm
```

<!-- install-check all expect=^serveslotd 0\. -->
```sh
serveslotd --version
```

The package installs `/usr/bin/serveslotd`, the systemd unit
`serveslotd.service`, the embedding library `libserveslot.so` with
`serveslot.h`, and the C and Python plugin SDKs (`serveslot_plugin.h`;
`serveslot_plugin.py` under `/usr/lib/python3/dist-packages` on Debian,
`/usr/share/serveslot/python` on Fedora/RHEL). It creates
`/var/lib/serveslot/slots` (plugins), `/var/lib/serveslot/state` and
`/etc/serveslot/trusted` (public keys for signed plugin packages). It does
not start the service.

## 3. A first plugin

A plugin is a folder with a `slot.toml` and an executable
(`docs/MANIFEST.md`). This one prints a line and waits:

<!-- install-check all -->
```sh
sudo mkdir -p /var/lib/serveslot/slots/hello
sudo tee /var/lib/serveslot/slots/hello/hello.sh >/dev/null <<'EOF'
#!/bin/sh
echo "hello from serveslot"
exec sleep 3600
EOF
sudo chmod 755 /var/lib/serveslot/slots/hello/hello.sh
printf 'name = "hello"\nversion = "1"\nexec = "hello.sh"\n' | sudo tee /var/lib/serveslot/slots/hello/slot.toml >/dev/null
sudo serveslotd check /var/lib/serveslot/slots && echo "slots ok"
```

Try it in the foreground for a few seconds (Ctrl-C, or here `timeout`,
stops serveslotd and its plugins); the plugin's output goes to its log:

<!-- install-check all expect=hello from serveslot -->
```sh
sudo timeout 3 serveslotd run /var/lib/serveslot/slots || true
sudo cat /var/lib/serveslot/state/hello/plugin.log
```

Then run it as a service (the plugin is up within a second or two):

<!-- install-check all systemd expect=1/1 plugins running -->
```sh
sudo systemctl enable --now serveslotd
sleep 2
systemctl status serveslotd --no-pager     # "1/1 plugins running"
```

Its log, and the plugins' output, follow with `journalctl -u serveslotd -f`.

What the unit does (watchdog, cgroups, sandbox, stop order): `docs/SERVER.md`.
Writing plugins in Rust, C or Python: `docs/PLUGINS.md`. Signed plugin
packages (`serveslotd pack`, `install`): `docs/PACKAGE.md`.

## 4. Upgrade

Install the newer package the same way (`apt-get install ./serveslot_<new>.deb`,
`dnf install ./serveslot-<new>.rpm`). A running service is restarted on the new
version by the package (`systemctl try-restart`); plugins stop for a moment
and start again. Plugins, manifests, state and trusted keys are kept. Going
back to an older package works the same way (`apt-get install
--allow-downgrades`, `dnf downgrade` or `rpm -U --oldpackage`). CI checks both
directions (`scripts/upgrade_check.py`). Before 1.0 a minor version may
break interfaces; read `CHANGELOG.md` first (`docs/VERSIONING.md`).

## 5. Desktop (user session)

On a desktop, serveslotd can run in your own session instead of as a system
service: no root, and plugins run as you. The packages install a user unit
for this; it is off until you enable it:

```sh
systemctl --user enable --now serveslotd
systemctl --user status serveslotd
```

Run as an ordinary user, every `serveslotd` command uses your own folders
(XDG base directories); as root it uses the system ones:

| | user | system (root) |
| --- | --- | --- |
| plugins | `~/.local/share/serveslot/slots` | `/var/lib/serveslot/slots` |
| state, logs, status socket | `~/.local/state/serveslot` | `/var/lib/serveslot/state` |
| trusted keys | `~/.config/serveslot/trusted` (if it exists, else `/etc/serveslot/trusted`) | `/etc/serveslot/trusted` |

So `serveslotd install plugin.slot`, `serveslotd uninstall <name>` and
`serveslotd status` need no `--root` or `--state-dir` in your session. To
keep plugins running after you log out: `loginctl enable-linger $USER`.

Without root, plugins share your user id: memory and CPU limits use cgroups
when your user manager delegates them (systemd does by default), and the
sandbox (Landlock, seccomp) still applies. Each plugin starts in its own
user namespace, which gives it a private `/dev` and network namespace
without root; where unprivileged user namespaces are off, serveslotd warns
and runs without them. See `SECURITY.md` for what holds in each mode.
A package upgrade does not restart user services: run `systemctl --user
restart serveslotd`. Removing the package leaves your own folders.
CI checks this setup (`scripts/user_session_check.py`,
`scripts/hostile_check.py --user`).

## 6. Remove

Debian and Ubuntu; `remove` keeps `/var/lib/serveslot` and `/etc/serveslot`,
`purge` deletes them too:

<!-- install-check deb -->
```sh
sudo apt-get remove -y serveslot
sudo apt-get purge -y serveslot
```

Fedora and the RHEL family keep the folders; delete them by hand if you
want them gone:

<!-- install-check rpm -->
```sh
sudo dnf remove -y serveslot
sudo rm -rf /var/lib/serveslot /etc/serveslot
```

<!-- install-check all -->
```sh
! command -v serveslotd && test ! -e /var/lib/serveslot && echo "removed"
```
