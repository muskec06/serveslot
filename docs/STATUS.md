# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-3/07 Windows'ta rakip kıyası.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-06 faz-3 ara-3](reports/2026-12-06-faz-3-ara-3.md)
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
| [06b-windows-paket](steps/faz-3/06b-windows-paket.md) | tamam | 14714f6 |
| [06c-windows-kendini-guncelleme](steps/faz-3/06c-windows-kendini-guncelleme.md) | tamam | 79de9a9 |
| [07-windows-kiyas](steps/faz-3/07-windows-kiyas.md) | bekliyor | |
| [08-faz3-kapisi](steps/faz-3/08-faz3-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)

## Devir notları (son 3)

### faz-3/06c-windows-kendini-guncelleme — tamam (79de9a9)
- Ne var: serveslotd handoff.rs (`launch`, `current_bin`, `is_child`, `watch_stop_event`, `HANDOFF_EXIT`=75, kill-on-close Job); lib.rs Windows başlatıcı dalı, `exec_self` çocukta 75 ile çıkar, `test_fail_hook` (SERVESLOT_TEST_FAIL_VERSION); selfupdate `bin_name()`, `running()`; winservice `file_logger`; prune Windows'ta çalışan sürüm klasörünü atlar
- Sonraki adımın kullanacağı: servis denetimi `scripts/windows_service_check.py` (17 denetim); bench Windows'ta hâlâ derlenmiyor (42 hata, 07)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: servis denetimleri 17/17 (v1 slottan, v2 SCM yeniden başlatmadan devralır, ilk başlangıçta düşen v3 v2'ye geri alınır, sc stop başlatıcı+çalışma zamanı+eklentileri bitirir) (run 47687918236, results/2026-12-06-x86-windows-guncelleme.json); güncellemede eklenti boşluğu ölçülmedi
- Karar: D-042; ACL/profil temizliği 07'ye taşındı
- Açık: SERVESLOT_TEST_FAIL_VERSION ürün kodunda test kancası; konsolda Ctrl+C hâlâ sınanmadı

### faz-3/06b-windows-paket — tamam (14714f6)
- Ne var: osutil `write_pointer`/`read_pointer` (Windows'ta işaretçi dosya), `rename` (Windows'ta reddi 5 s yeniden dener), `write_synced`; install `read_link` pub; güven/slot varsayılanları C:\ProgramData\Serveslot\...; package testi Windows'ta; servis denetimine paket bölümü
- Sonraki adımın kullanacağı: `install::read_link(slot, "current")`; selfupdate trial dosyası artık Windows'ta yazılabiliyor; `exec_self` Windows'ta hâlâ hata (06c)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: package 1/1, servis denetimleri 12/12 (imzalı v1 çalışır, çöken v2 geri alınır, güvenilmeyen imza reddedilir) (run 47685139192, results/2026-12-06-x86-windows-paket.json)
- Karar: D-041; 06b → 06b/06c bölündü
- Açık: AppContainer profili ve ACL girdileri eklenti kaldırılınca kalıyor (06c)

### faz-3/06a-windows-servis — tamam (612ec7b)
- Ne var: serveslotd winservice.rs (`dispatch(Job)`, `service_main`, `handler` STOP/SHUTDOWN, `eventlog_sink`, `report`, `env_sink`); main.rs `parse_run` + `service run` alt komutu; service_none `syslog_sink` = olay günlüğü (SERVESLOT_EVENTLOG=1); scripts/windows_service_check.py + CI adımı
- Sonraki adımın kullanacağı: servis günlüğü `<state>\serveslotd.log` ("<ad> Running { pid: N }" satırları); `exec_self` Windows'ta hâlâ hata döner (06b)
- Çalıştır: Actions "windows" (adım "Windows service")
- Ölçüm: Windows Server 2025: servis denetimleri 9/9 (SCM başlatır, olay günlüğünde 17 ticker satırı, taskkill edilen eklenti yalnız kendisi, öldürülen serveslotd SCM ile döner ve eski eklenti kalmaz, sc stop hepsini durdurur) (run 47680491213, results/2026-12-06-x86-windows-servis.json)
- Karar: D-040; adım 06a/06b diye bölündü
- Açık: olay kaynakları kayıtsız (Event Viewer "açıklama bulunamadı" notu); konsolda Ctrl+C sınanmadı
