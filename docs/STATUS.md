# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-3/06b Windows paket ve kendini güncelleme.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-06 faz-3 ara-2](reports/2026-12-06-faz-3-ara-2.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 12 | aktif |

## Faz 3

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-windows-ortam](steps/faz-3/01-windows-ortam.md) | tamam | 3d34fd9 |
| [02a-windows-kontrol-kanali-handle](steps/faz-3/02a-windows-kontrol-kanali-handle.md) | tamam | 9c7e66d |
| [02b-windows-sdk](steps/faz-3/02b-windows-sdk.md) | tamam | 51623c0 |
| [02c-windows-cekirdek-surec](steps/faz-3/02c-windows-cekirdek-surec.md) | tamam | 11e356c |
| [02d-windows-serveslotd](steps/faz-3/02d-windows-serveslotd.md) | tamam | 46a0b88 |
| [03-windows-uyandirma](steps/faz-3/03-windows-uyandirma.md) | tamam | 7a53402 |
| [04-windows-sandbox](steps/faz-3/04-windows-sandbox.md) | tamam | 9367db6 |
| [05-windows-sinirlar](steps/faz-3/05-windows-sinirlar.md) | tamam | 87be5ff |
| [05b-windows-c-python-sdk](steps/faz-3/05b-windows-c-python-sdk.md) | tamam | 4017d1b |
| [06a-windows-servis](steps/faz-3/06a-windows-servis.md) | tamam | 612ec7b |
| [06b-windows-paket-guncelleme](steps/faz-3/06b-windows-paket-guncelleme.md) | bekliyor | |
| [07-windows-kiyas](steps/faz-3/07-windows-kiyas.md) | bekliyor | |
| [08-faz3-kapisi](steps/faz-3/08-faz3-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)

## Devir notları (son 3)

### faz-3/06a-windows-servis — tamam (612ec7b)
- Ne var: serveslotd winservice.rs (`dispatch(Job)`, `service_main`, `handler` STOP/SHUTDOWN, `eventlog_sink`, `report`, `env_sink`); main.rs `parse_run` + `service run` alt komutu; service_none `syslog_sink` = olay günlüğü (SERVESLOT_EVENTLOG=1); scripts/windows_service_check.py + CI adımı
- Sonraki adımın kullanacağı: servis günlüğü `<state>\serveslotd.log` ("<ad> Running { pid: N }" satırları); `exec_self` Windows'ta hâlâ hata döner (06b)
- Çalıştır: Actions "windows" (adım "Windows service")
- Ölçüm: Windows Server 2025: servis denetimleri 9/9 (SCM başlatır, olay günlüğünde 17 ticker satırı, taskkill edilen eklenti yalnız kendisi, öldürülen serveslotd SCM ile döner ve eski eklenti kalmaz, sc stop hepsini durdurur) (run 47680491213, results/2026-12-06-x86-windows-servis.json)
- Karar: D-040; adım 06a/06b diye bölündü
- Açık: olay kaynakları kayıtsız (Event Viewer "açıklama bulunamadı" notu); konsolda Ctrl+C sınanmadı

### faz-3/05b-windows-c-python-sdk — tamam (4017d1b)
- Ne var: sdk/c/serveslot_plugin.h platform katmanı (`ssp__send_frame`, `ssp__recv_raw`, `ssp__map`, `ssp__wait/wake(topic)`, `ssp_handle`, Windows'ta `notify_event`); sdk/python `_k32` ctypes, `_map_view`, `Topic._wait`; örneklerde `sleep_us`/`idle`; sdks ve polyglot testleri Windows'ta (clang, python.exe + betik argümanı)
- Sonraki adımın kullanacağı: testlerde `allow_app_containers(prefix)` (icacls *S-1-15-2-1); C/Python'da lossless imleç yok (release olayı kapatılır)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: sdks 2/2 (1500 kayıt, gaps=0 lost=0), polyglot 1/1 (300×4 KiB, bad 0, c1b2) (run 47672892229, results/2026-12-06-x86-windows-c-python-sdk.json); hız ölçülmedi (07)
- Karar: D-039
- Açık: `ssp_connect`/`Client.connect` Windows'ta yok (aracılı soket 06/sonra); cl.exe desteklenmiyor

### faz-3/05-windows-sinirlar — tamam (87be5ff)
- Ne var: platform/windows/limits.rs (`Prepared{memory_limit, cpu_rate, port}`, `prepare`, `attach`, `oom_kills`, `enforce`); child.rs `new_job(limits)`; testee `spin` kipi (Windows'ta `GetProcessTimes` ile CPU ms); tests/limits.rs Windows'ta açık + `cpu_percent_caps_a_spinning_plugin`
- Sonraki adımın kullanacağı: `Spawn.limits`; Job tamamlama portu slot başına (06 servis kapanışında da kullanılabilir)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: bellek aşımı → OutOfMemory, uyarı yok; cpu_percent=20 ile 2000 ms dönen eklenti 484 ms CPU aldı (tek örnek; run 47666938959, results/2026-12-06-x86-windows-sinirlar.json)
- Karar: D-038
- Açık: bellek sınırı taahhüt (commit) belleği, Linux'taki RSS değil; ayırma reddi eklentide hata olarak da görünebilir
