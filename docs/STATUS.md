# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-0/06-faz0-kapisi
**Rapor sayacı:** 4/4 (faz raporu 06'da) tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-04 faz-0 ara](reports/2026-12-04-faz-0-ara.md)
**Tamamlanan fazlar:** yok

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | aktif |
| 1 | Linux sunucu ve masaüstü ürünü | — | bekliyor |
| 2 | macOS | — | bekliyor |
| 3 | Windows | — | bekliyor |

## Faz 0

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-iskelet](steps/faz-0/01-iskelet.md) | tamam | ba08387 |
| [02-kiyas-duzenegi](steps/faz-0/02-kiyas-duzenegi.md) | tamam | 0036f81 |
| [03a-kiyas-grpc](steps/faz-0/03a-kiyas-grpc.md) | tamam | 056a0b6 |
| [03b-kiyas-wasm](steps/faz-0/03b-kiyas-wasm.md) | tamam | 9f97cc9 |
| [03c-kiyas-docker](steps/faz-0/03c-kiyas-docker.md) | tamam | abfe1ad |
| [04a-sunucu-systemd](steps/faz-0/04a-sunucu-systemd.md) | tamam | 6541c17 |
| [04b-sunucu-yuk](steps/faz-0/04b-sunucu-yuk.md) | tamam | 24d4dd3 |
| [05-gomulu-kip](steps/faz-0/05-gomulu-kip.md) | tamam | f1b749d |
| [06-faz0-kapisi](steps/faz-0/06-faz0-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Yok. Kullanıcı kararları devretti (2026-12-04). Lisans/yayın sonra (D-001); ad kapıda (D-009).

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-0/04a-sunucu-systemd — tamam (6541c17)
- Ne var: hostslotd/src/systemd.rs (`notify`, `watchdog_interval`, `Journal`, `LogFollower`), lib.rs `run` (READY/STATUS/WATCHDOG/STOPPING, journald aktarımı), packaging/hostslotd.service, docs/SERVER.md, scripts/systemd_check.py, hostslot-stage `ticker`/`crash`. 04 adımı 04a/04b'ye bölündü.
- Sonraki adımın kullanacağı: systemd_check.py'deki kapsayıcı düzeneği (ubuntu:24.04 + systemd 255, privileged, cgroupns=host)
- Çalıştır: `sudo python3 scripts/systemd_check.py --out results/<tarih>-x86-systemd-check.json` (~30 sn)
- Ölçüm: start→READY 68 ms, stop 87–89 ms (4 eklenti, aynı VM); 9/9 kontrol geçti.
- Karar: D-011; varsayılan durum klasörü /var/lib/hostslot/state.
- Açık: makine cgroup v1 → eklenti başına cgroup v2 (Delegate=yes) sınanmadı; çalışırken eklenen eklentinin ilk satırları journald'a gitmeyebilir (izleme ilk görüldüğü yerden başlar).

### faz-0/04b-sunucu-yuk — tamam (24d4dd3)
- Ne var: scripts/load_test.py (100 eklenti: 45 src→sink çifti 4 KB×100/s, 9 ticker, 1 çöken; NOTIFY_SOCKET ile READY; örnekleme + eğim)
- Çalıştır: `sudo python3 scripts/load_test.py --duration 3660 --out results/<tarih>-x86-sunucu-yuk.json`
- Ölçüm (results/2026-12-04-x86-sunucu-yuk.json, aynı VM, cgroup v1): READY 200 ms; hostslotd RSS 3.9 MB, 111 iş parçacığı, 348 fd; ağaç PSS 19.6 MB (eklenti başına ~0.16 MB PSS, ~1.25 MB RSS). 1 saat: hostslotd RSS 3900→3988 KB (düzleşiyor), fd/iş parçacığı sabit, ağaç PSS +77 KB; 329 çöküş-yeniden başlatma, diğer eklentilerde 0; alıcılarda kayıp 0.
- Açık: journald açıkken ve cgroup v2'de ölçülmedi.

### faz-0/05-gomulu-kip — tamam (f1b749d)
- Ne var: crates/hostslot (`Host::builder().config().start()`, `publisher`, `subscriber`, `events`, `Event`; ffi.rs C ABI + include/hostslot.h), bin `hostslot-demo-relay`, `hostslot-demo-frames`, tests/embedded.rs (3 test), scripts/embedded_demo.sh
- Ölçüm (results/2026-12-04-x86-gomulu.json, 64 KB × 1000 fps, 10 000 çerçeve, 2000'de bir çöküş): 4 yeniden başlatma, her biri ~22 ms (20 ms backoff + ~2 ms), çöküş başına 26.5 çerçeve kayıp (toplam %1.06), çıktı hatası 0, uygulama ayakta; p50 72 µs.
- Karar: D-012. Açık: uygulama yayıncısı manifestte yok (abonesi olan konu "yayıncı yok" uyarısıyla açılıyor); C ABI hata metni yok (taslak).
