# Faz 6 — eski devir notları

### faz-6/01-kullanici-oturumu — tamam (e2cc3ec)
- Ne var: crates/serveslotd/src/paths.rs (`Paths::user_from`, `defaults`: root değilse XDG klasörleri); `run [<klasör>]`; packaging/serveslotd-user.service (systemd --user, Type=notify, Delegate=yes); deb/rpm kullanıcı birimi; `supervisor::Config::cgroup_always` (serveslotd'de açık: her eklentiye kendi cgroup'u + pids.max); scripts/user_session_check.py; linux.yml `user-session` işi; INSTALL §5
- Sonraki adımın kullanacağı: `paths::defaults()`, `supervisor::is_root()`, user_session_check.py (yalıtım denetimleri buraya eklenebilir)
- Çalıştır: `sudo python3 scripts/user_session_check.py --bin target/release`
- Ölçüm: 15/15 iki mimaride; hazır olma 121,2 ms / durma 95,2 ms (x86, Xeon 6975P-C), 169,6 / 133,2 ms (arm64); CI run 48095273347; results/2026-12-08-{x86,arm64}-kullanici-oturumu.json
- Karar: D-065 (XDG, birim varsayılan kapalı, yükseltme kullanıcı servislerini yeniden başlatmaz), D-066 (cgroup_always)
- Açık/sorun: root'suz kipte mount ad alanı yok → eklenti /dev görür (faz-6/02); Rlimit kipinde aynı uid için süreç sınırı yok; systemd dışında durunca slot-* cgroup klasörleri silinmez
