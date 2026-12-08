# 01 — Kullanıcı oturumunda serveslotd (root'suz)

**Amaç:** Masaüstünde serveslotd kullanıcının kendi oturumunda, root olmadan çalışır: `systemctl --user` birimi, kullanıcı klasörlerinde durum ve yuvalar, eklentiler aynı kullanıcıyla ama kum havuzunda.

**Önkoşul:** Faz 5.

**Oku:** packaging/serveslotd.service, crates/serveslotd/src/main.rs (run argümanları), docs/SERVER.md, docs/INSTALL.md.

**Yapılacaklar**
- `packaging/serveslotd-user.service` (Type=notify, `%h/.local/share/serveslot` yuvaları, `$XDG_RUNTIME_DIR` durum soketi); deb/rpm paketine eklenir, varsayılan kapalı.
- serveslotd root değilken varsayılanlar: XDG yolları; kimlik değişimi yok; cgroup yerine kullanıcı birimine devredilen cgroup (systemd `Delegate=yes`) varsa kullan, yoksa RLIMIT yedeği.
- `serveslotd status` kullanıcı kipinde aynı çalışır.
- Test: systemd konteynerinde `loginctl enable-linger` + kullanıcı birimiyle bir eklenti çalışır, çöker, yeniden başlar; CI işi.

**Bitti sayılır:** kullanıcı birimiyle eklenti çalışıyor; CI'da iki mimaride yeşil; INSTALL.md "Desktop (user session)" bölümü.

**Kapsam dışı:** Flatpak/Snap paketleri; GUI.
