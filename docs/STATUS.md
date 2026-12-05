# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-2/01 macOS ortamı (GitHub Actions macos-15; .github/workflows/macos.yml).
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-05 faz-1 faz sonu](reports/2026-12-05-faz-1-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 8 | aktif |
| 3 | Windows | — | bekliyor |

## Faz 2

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-macos-ortam](steps/faz-2/01-macos-ortam.md) | bekliyor | |
| [02-platform-arayuzu](steps/faz-2/02-platform-arayuzu.md) | bekliyor | |
| [03-macos-bellek-ve-sinyal](steps/faz-2/03-macos-bellek-ve-sinyal.md) | bekliyor | |
| [04-macos-sandbox](steps/faz-2/04-macos-sandbox.md) | bekliyor | |
| [05-macos-sinirlar](steps/faz-2/05-macos-sinirlar.md) | bekliyor | |
| [06-macos-servis](steps/faz-2/06-macos-servis.md) | bekliyor | |
| [07-macos-kiyas](steps/faz-2/07-macos-kiyas.md) | bekliyor | |
| [08-faz2-kapisi](steps/faz-2/08-faz2-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-1/10b-faz1-kapisi — tamam (faz sonu commit)
- Ne var: scripts/gate_faz1.py ölçüt 5 (serveslotd medya hattı) + 9 (journald kancası, kendini güncelleme); gate_faz0.py ölçüt 3 5 dönüşümlü tur (D-027); docs/steps/faz-2/01–08; rapor docs/reports/2026-12-05-faz-1-faz-sonu.md
- Sonraki adımın kullanacağı: .github/workflows/macos.yml + scripts/ci_build.py (crate başına derleme, hatalar GitHub açıklaması ve macos-build.json)
- Çalıştır: `sudo python3 scripts/gate_faz1.py --out results/<tarih>-x86-gate-faz1.json`
- Ölçüm: kapı 9/9 (x86 4 vCPU VM; results/2026-12-05-x86-gate-faz1-10b.json); ilk koşu 8/9 (Wasm 4 MiB 0.98×, tek tur)
- Karar: D-027, D-028 (kullanıcı: devam, macOS GitHub Actions'ta); D-026 lisans
- Açık: macOS hata listesi Actions açıklamalarından okunur (gh api check-runs/.../annotations)

### faz-1/06b-kendini-guncelleme — tamam (c71431a)
- Ne var: serveslotd lib.rs `run_with_runtime(dir, cfg, stop, runtime_root, log)` + `exec_self`; main.rs `--runtime-root`; packaging/serveslotd-runtime.conf (drop-in, `current` bağlantısından başlatır); tests/runtime_update.rs; systemd_check.py çalışma zamanı bölümü
- Sonraki adımın kullanacağı: `sudo python3 scripts/systemd_check.py` 16 ölçüt (kapı ölçütü olarak kullanılabilir)
- Çalıştır: `cargo test -p serveslotd --test runtime_update -- --nocapture`
- Ölçüm: systemd altında eklenti kesintisi 28.6–30.4 ms (3 koşu), aynı pid, 0 yeniden başlatma; çöken sürüm 1 systemd yeniden başlatmasıyla geri alındı (x86 4 vCPU VM; results/2026-12-05-x86-systemd-check.json)
- Karar: D-025
- Açık: eklentiler devredilmiyor, durdurulup yeniden başlıyor; ilk açılıştaki geri almada exec başarısız olursa kötü ikili çalışmaya devam eder (uç durum)

### faz-1/04-gunluk-kancasi — tamam (67de85b)
- Ne var: serveslot-core logfile.rs (`LineSink`, `RotatingLog::pump(src, sink)`), supervisor `Config.line_sink`; serveslotd systemd.rs `journal_sink()`; LogFollower kaldırıldı
- Sonraki adımın kullanacağı: `Config { line_sink: Some(LineSink::new(|name, line| ..)), .. }` (gömülü kip de kullanabilir)
- Çalıştır: `cargo test -p serveslotd --test smoke line_sink` · `sudo python3 scripts/systemd_check.py`
- Ölçüm: systemd_check 12/12 ok, hazır 95 ms, durma 155 ms (x86 4 vCPU VM; results/2026-12-05-x86-systemd-check.json)
- Karar: D-024 (D-011 değişti)
- Açık: satır alıcısı log iş parçacığında çağrılır; yavaş alıcı eklentiyi boru dolunca bekletir (journald datagramı hızlı)
