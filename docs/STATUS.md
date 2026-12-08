# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-6/02 Root olmadan yalıtım.
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-08 faz-5 faz sonu](reports/2026-12-08-faz-5-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | tamam |
| 6 | Linux masaüstü | 6 | aktif |

## Faz 6


| Adım | Durum | Commit |
| --- | --- | --- |
| [01-kullanici-oturumu](steps/faz-6/01-kullanici-oturumu.md) | tamam | e2cc3ec |
| [02-kok-olmadan-yalitim](steps/faz-6/02-kok-olmadan-yalitim.md) | bekliyor | |
| [03-gomulu-kip-saglamligi](steps/faz-6/03-gomulu-kip-saglamligi.md) | bekliyor | |
| [04-ornek-masaustu-uygulama](steps/faz-6/04-ornek-masaustu-uygulama.md) | bekliyor | |
| [05-bosta-maliyet](steps/faz-6/05-bosta-maliyet.md) | bekliyor | |
| [06-faz6-kapisi](steps/faz-6/06-faz6-kapisi.md) | bekliyor | |
## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-6/01-kullanici-oturumu — tamam (e2cc3ec)
- Ne var: crates/serveslotd/src/paths.rs (`Paths::user_from`, `defaults`: root değilse XDG klasörleri); `run [<klasör>]`; packaging/serveslotd-user.service (systemd --user, Type=notify, Delegate=yes); deb/rpm kullanıcı birimi; `supervisor::Config::cgroup_always` (serveslotd'de açık: her eklentiye kendi cgroup'u + pids.max); scripts/user_session_check.py; linux.yml `user-session` işi; INSTALL §5
- Sonraki adımın kullanacağı: `paths::defaults()`, `supervisor::is_root()`, user_session_check.py (yalıtım denetimleri buraya eklenebilir)
- Çalıştır: `sudo python3 scripts/user_session_check.py --bin target/release`
- Ölçüm: 15/15 iki mimaride; hazır olma 121,2 ms / durma 95,2 ms (x86, Xeon 6975P-C), 169,6 / 133,2 ms (arm64); CI run 48095273347; results/2026-12-08-{x86,arm64}-kullanici-oturumu.json
- Karar: D-065 (XDG, birim varsayılan kapalı, yükseltme kullanıcı servislerini yeniden başlatmaz), D-066 (cgroup_always)
- Açık/sorun: root'suz kipte mount ad alanı yok → eklenti /dev görür (faz-6/02); Rlimit kipinde aynı uid için süreç sınırı yok; systemd dışında durunca slot-* cgroup klasörleri silinmez

### faz-5/06-faz5-kapisi — tamam (3e1b44a)
- Ne var: scripts/gate_faz5.py (`--evidence <dir>`: upgrade/soak/guvenlik/gate-faz4-{x86,arm64}.json + fuzz.json; status testlerini kendisi koşar); docs/reports/2026-12-08-faz-5-faz-sonu.md
- Sonraki adımın kullanacağı: kanıt CI'dan: linux.yml (soak_minutes=120), fuzz.yml (minutes=30), release.yml (tag) aynı commit'te
- Çalıştır: `python3 scripts/gate_faz5.py --evidence <indirilen artefaktlar>`
- Ölçüm: 6/6; RSS 4946→5004 KB x86 (Xeon 6975P-C), 4394→4436 KB arm64; fuzz 0 bulgu; saldırgan 60/60; Faz 4 kapısı 10/10 (rc.2 taslağı) (results/2026-12-08-gate-faz5.json)
- Karar: D-063
- Açık: x86 RSS 5 MB sınırında; `pids.max` yolu sınanmadı; özel açık bildirimi kapalı; sonraki faz kullanıcı kararı

### faz-5/05-guvenlik-gozden-gecirme — tamam (a39285b)
- Ne var: scripts/hostile_check.py (root; victim/hostile/forkbomb/hog yuvaları, 60 ölçüt); testee `victim`, `hostile`, `forkbomb` kipleri; manifest `limits.processes` (varsayılan 512; cgroup `pids.max`, yoksa RLIMIT_NPROC); SECURITY.md; linux.yml `hostile` işi
- Sonraki adımın kullanacağı: `sudo python3 scripts/hostile_check.py --out f.json` (kapı betiği çağırabilir)
- Çalıştır: `sudo python3 scripts/hostile_check.py`
- Ölçüm: 60/60 iki mimaride; fork bombası 507–508 süreçte durdu, bellek oburu signal 6 ile durdu (CI run 48023059220: Xeon 6975P-C x86_64, Azure arm64; results/2026-12-08-{x86,arm64}-guvenlik.json)
- Bulgu: eklenti süreç sayısı sınırsızdı (3000'e çıktı) → düzeltildi. Belgelenen sınırlar: diğer eklentilerin cmdline'ı ve fd numaraları görünür, netlink açılabilir
- Karar: D-062
- Açık: cgroup `pids.max` yolu hiçbir yerde sınanmadı (yerel ve CI koşucularında cgroup v2 devredilemiyor, RLIMIT yedeği çalıştı); GitHub özel açık bildirimi depoda kapalı (kullanıcı ayarı)

