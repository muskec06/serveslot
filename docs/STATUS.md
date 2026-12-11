# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-8/06d2 Unix soketleri, süreç kaçışı, yollar.
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-11 faz-8 ara 2](reports/2026-12-11-faz-8-ara-2.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074), Faz 7 masaüstü akışı (kapı geçti 2026-12-10, D-082)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | tamam |
| 6 | Linux masaüstü | 8 | tamam |
| 7 | Masaüstü akışı ve gömülü kip uyandırıcıları | 6 | tamam |
| 8 | Güvenlik denetimi ve sertleştirme | 7 | aktif |

## Faz 8

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-tehdit-modeli](steps/faz-8/01-tehdit-modeli.md) | tamam | (ece4685) |
| [02-bagimlilik-aciklari](steps/faz-8/02-bagimlilik-aciklari.md) | tamam | (2eebc19) |
| [03a-paylasimli-bellek-saldirilari](steps/faz-8/03a-paylasimli-bellek-saldirilari.md) | tamam | (ba0579b) |
| [03b-paylasimli-bellek-duzeltmeler](steps/faz-8/03b-paylasimli-bellek-duzeltmeler.md) | tamam | (0af6637) |
| [03c-halka-fuzz](steps/faz-8/03c-halka-fuzz.md) | tamam | (949c138) |
| [03d-okuyucu-imlec-sayfalari](steps/faz-8/03d-okuyucu-imlec-sayfalari.md) | tamam | (b111eff) |
| [04-unsafe-denetimi](steps/faz-8/04-unsafe-denetimi.md) | tamam | (ba0dbbc) |
| [05a-paylasimli-bellek-macos-windows](steps/faz-8/05a-paylasimli-bellek-macos-windows.md) | tamam | (b344c37) |
| [05b-macos-windows-saldirgan](steps/faz-8/05b-macos-windows-saldirgan.md) | tamam | (25d9949) |
| [06a-paket-guncelleme-saldirilari](steps/faz-8/06a-paket-guncelleme-saldirilari.md) | tamam | (6276c7e) |
| [06b-bagimsiz-kod-incelemesi](steps/faz-8/06b-bagimsiz-kod-incelemesi.md) | tamam | (a896523) |
| [06c-paylasimli-bellek-inceleme-duzeltmeleri](steps/faz-8/06c-paylasimli-bellek-inceleme-duzeltmeleri.md) | tamam | (3f3b3a9) |
| [06d1-seccomp-yetenekler](steps/faz-8/06d1-seccomp-yetenekler.md) | tamam | (935968c) |
| [06d2-soket-surec-yol](steps/faz-8/06d2-soket-surec-yol.md) | bekliyor | |
| [06e-kurulum-daemon-inceleme-duzeltmeleri](steps/faz-8/06e-kurulum-daemon-inceleme-duzeltmeleri.md) | bekliyor | |
| [07-faz8-kapisi](steps/faz-8/07-faz8-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-8/06d1-seccomp-yetenekler — tamam (935968c)
- Ne var: child.rs `drop_root_capabilities` (kök kalan eklenti: sınır kümesi boş, SECBIT_NOROOT kilitli, capset boş); sandbox.rs aygıt mknod reddi, `needs.net` yoksa soket izin listesi (AF_UNIX, AF_NETLINK); tablolar: fanotify_init, pidfd_getfd, process_madvise, arm socketcall; 06d → 06d1/06d2
- Sonraki adımın kullanacağı: testee `hostile::hardening(pid)`; sandbox.rs `run_args` (BPF yorumlayıcı arg0–2)
- Çalıştır: `cargo test -p serveslot-core --test sandbox` · `sudo python3 scripts/hostile_check.py --bin target/release`
- Ölçüm: hostile_check kök kip 68/68 (x86 Xeon konteyner, results/2026-12-11-x86-guvenlik-06d1.json)
- Karar: D-095
- Açık/sorun: tablo üreteci (scripts/gen_seccomp_tables.py) repoda hiç yoktu; tablolar elle, yerel ABI libc'ye karşı testli

### faz-8/06c-paylasimli-bellek-inceleme-duzeltmeleri — tamam (3f3b3a9)
- Ne var: ring.rs/C/Python yayıncı sınırı `scan(seq)` (min(sonraki kayıt, en düşük imleç)+kapasite; `joins` yalnız ipucu), `EarlyWakes` (8 boş erken uyanma → 5 ms uyku), Python ARM çitleri, C 64-bit boyut + fstat; supervisor `stall_kills` (5 öldürmede Failed)
- Sonraki adımın kullanacağı: testee `ringattack joins-frozen`; `freeze` artık gerçekten katılıyor
- Çalıştır: `cargo test -p serveslot-core --test sdks` (10 saldırı + `stall_guard_gives_up_on_a_reader_that_always_stalls`)
- Ölçüm: joins-frozen ve freeze'de 3 kurban 1500/1500 kayıpsız; freeze saldırganı "held back ... 5 times" ile Failed (x86 konteyner, results/2026-12-11-x86-paylasimli-bellek-duzeltmeleri.json)
- Karar: D-094
- Açık/sorun: ödünç dilim düşman yayıncıda değişebilir (S2) → belgelendi; CI linux/windows/audit yeşil, macOS 4 denemede runner alamadı (GitHub arm64 kapasitesi) → sonraki push doğrular

### faz-8/06b-bagimsiz-kod-incelemesi — tamam (a896523)
- Ne var: 4 bağımsız inceleyici (kontrol/bus, SDK, kurulum/daemon, sandbox) → 29 bulgu (6 yüksek); düzeltilen: wire `recv_plain` (Windows'ta eklentiden tanıtıcı alınmaz, akışta fd sınırı), linux `shared_memory_ro` memfd'yi 0 moduna çeker, package `portable_component` (Windows `C:` kaçışı), install `check_component` (ayrılmış sürüm adları)
- Sonraki adımın kullanacağı: results/2026-12-11-guvenlik-incelemesi.json (her bulgu → 06c/06d/06e)
- Çalıştır: `cargo test -p serveslot-proto plain_receiver_refuses_fds` · `cargo test -p serveslot-core --lib readonly_fd`
- Ölçüm: K1 yeniden üretildi (memfd 0777, /proc ile O_RDWR; fchmod 0 sonrası başka uid EACCES), x86 Xeon konteyner
- Karar: D-093; kalan bulgular 06c/06d/06e adımlarına
- Açık/sorun: aynı uid'li eklenti (kullanıcı oturumu, RunAs::Same) memfd modunu geri çevirebilir (06d); 2 yüksek sandbox bulgusu (X1 Unix soket, X2 kök yetenekler) açık
