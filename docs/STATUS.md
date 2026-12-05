# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-1/10b Faz 1 kapısı: yarım, 1. ölçüt (Faz 0 ölçüt 3, 4 MiB Wasm) gürültüyle kaldı; kullanıcı kararı bekleniyor.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-05 faz-1 ara (2)](reports/2026-12-05-faz-1-ara-2.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 10 | aktif |
| 2 | macOS | — | bekliyor |
| 3 | Windows | — | bekliyor |

## Faz 1

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-yeni-ad](steps/faz-1/01-yeni-ad.md) | tamam | 283d92d |
| [02-edgeslot-buyuk-kayit](steps/faz-1/02-edgeslot-buyuk-kayit.md) | tamam | 8a525e5 (Edgeslot 264a990, dal) |
| [03-edgeslot-kopyasiz-okuma](steps/faz-1/03-edgeslot-kopyasiz-okuma.md) | tamam | 83ab61b (Edgeslot 06b72dc, dal) |
| [04-gunluk-kancasi](steps/faz-1/04-gunluk-kancasi.md) | tamam | 67de85b |
| [05-sdk-c-python](steps/faz-1/05-sdk-c-python.md) | tamam | e327e30 |
| [06a-paket-geri-alma](steps/faz-1/06a-paket-geri-alma.md) | tamam | da24144 |
| [06b-kendini-guncelleme](steps/faz-1/06b-kendini-guncelleme.md) | tamam | c71431a |
| [07a-medya-hatti-olcum](steps/faz-1/07a-medya-hatti-olcum.md) | tamam | d3f1e38 |
| [07c-dagitim-olcum](steps/faz-1/07c-dagitim-olcum.md) | tamam | 642d5ae |
| [07b-medya-hatti-serveslotd](steps/faz-1/07b-medya-hatti-serveslotd.md) | tamam | 3d853d6 |
| [08-cgroup-v2-olcum](steps/faz-1/08-cgroup-v2-olcum.md) | tamam | 7742db2 |
| [09-belgeler](steps/faz-1/09-belgeler.md) | tamam | 7061632 |
| [10a-faz1-ara-kapi](steps/faz-1/10a-faz1-ara-kapi.md) | tamam | 802e5da |
| [10b-faz1-kapisi](steps/faz-1/10b-faz1-kapisi.md) | yarım | kapı 8/9; kullanıcı kararı bekliyor |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Faz 2 (macOS) için deneme makinesi: Mac (Remote Control) ya da ücretli CI (docs/plans/faz-2-taslak.md).
- Kararlar devredildi (2026-12-04). Lisans/yayın sonra (D-001); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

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

### bağımsızlık (D-023) — tamam (9e74af1)
- Ne var: crates/serveslot-core, serveslot-proto, serveslot-sdk (sabit rev 06b72dc'den alınıp yeniden adlandırıldı); sdk/c/serveslot_plugin.h (`ssp_`), sdk/python/serveslot_plugin.py; docs/PROTOCOL.md, MANIFEST.md, PACKAGE.md; Edgeslot git bağımlılığı ve scripts/sdk_path.sh yok
- Sonraki adımın kullanacağı: çekirdek değişikliği doğrudan crates/serveslot-core'da (supervisor.rs log iş parçacığı → 04; selfupdate.rs → 06b)
- Çalıştır: `bash scripts/check.sh` (99 test yeşil); `python3 scripts/doc_check.py` 3/3
- Karar: D-023 (D-003/015/016/021'in yerine). Ortam değişkenleri SERVESLOT_*, paket imza etiketi `serveslot .slot v1`; bench yol adları `ring`, `ring-copy`, `ring-lossless`.
- Açık: edgeslotd CLI'sini çalıştıran çekirdek testleri (check_cli, install, live_update, package, rollback, runtime_update, supervisor) alınmadı; serveslotd testleri paket/geri almayı kapsıyor, supervisor testi 04/06b'de serveslotd'ye taşınmalı.
