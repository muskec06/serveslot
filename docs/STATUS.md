# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-3/08 Faz 3 kapısı.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-07 faz-3 ara-4](reports/2026-12-07-faz-3-ara-4.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 15 | aktif |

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
| [07a-windows-ipc-kiyas](steps/faz-3/07a-windows-ipc-kiyas.md) | tamam | 6d313bb |
| [07b-windows-dagitim-wasm](steps/faz-3/07b-windows-dagitim-wasm.md) | tamam | 8c30c17 |
| [07c-windows-medya](steps/faz-3/07c-windows-medya.md) | tamam | 1eea92c |
| [07d-windows-acl-uyandirma](steps/faz-3/07d-windows-acl-uyandirma.md) | tamam | 1cae8a7 |
| [08-faz3-kapisi](steps/faz-3/08-faz3-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)

## Devir notları (son 3)

### faz-3/07d-windows-acl-uyandirma — tamam (1cae8a7)
- Ne var: `serveslotd uninstall` + install `mark_removed`/`delete_removed`; `Supervisor::remove` (Windows: `sandbox::forget` profili ve SID ACE'lerini siler, `container_sid`); `serveslot-bench idle`; scripts/docker_probe.py; CI girdisi `quick`
- Sonraki adımın kullanacağı: Windows ölçümlerinin tamamı results/2026-12-0{6,7}-x86-win-*.json; servis denetimi 17/17
- Çalıştır: Actions "windows" (quick=true kısa koşu)
- Ölçüm: boşta abone EPYC 7763: halka 1,57 M çevrim/s, kayıpsız 1,79 M (<%0,1 çekirdek), uyandırma 46–53 µs (run 47762272494, results/2026-12-07-x86-win-uyandirma.json); Docker: koşucuda yalnız Windows konteyneri, Linux ölçülemedi (results/2026-12-07-x86-win-docker.json)
- Karar: D-045 (kaldırma işareti)
- Açık: "ikinci v2" aslında geri alan v3 sürecinin yanıltıcı log satırıydı; artık "handing over" yazar, denetim tek v2 ister

### faz-3/07c-windows-medya — tamam (1eea92c)
- Ne var: paths `Setup::consumer`/`Setup::child_args`/`paths::producer` (adresli ve handle'lı yollar tek yerden); pipeline/plugin Windows'ta (varsayılan yollar AF_UNIX, adlandırılmış boru, halkalar, gRPC); tests/media_plugins.rs Windows'ta; scripts/media_serveslotd.py Windows'ta (Get-Process CPU, Win32_Process); CI adımı "Media pipeline"
- Sonraki adımın kullanacağı: bench'in tamamı Windows'ta; servis denetiminde `rt_v2_starts_after_v3` = iki v2 başlangıcı (3464, 3596)
- Çalıştır: Actions "windows"
- Ölçüm: EPYC 9V45 4 vCPU Server 2025, 1080p, 30 fps: serveslotd eklentileri 1,61 ms CPU/kare, p50 1,77 ms; AF_UNIX 3,33 ms, 2,89 ms; gRPC akış 12,5 ms, 7,74 ms; azami 636 / 569 fps (run 47745316275, results/2026-12-07-x86-win-medya{,-serveslotd,-buf}.json)
- Karar: 07c → 07c/07d bölündü
- Açık: Windows CPU zamanı 15,6 ms adımlı (sütun kaba); azami hızda kayıpsız satırlar kuyrukta bekler (p50 24 ms)

### faz-3/07b-windows-dagitim-wasm — tamam (8c30c17)
- Ne var: fanout.rs Windows'ta (AF_UNIX, TCP üzerinden gRPC, olaylı halka; `ring_setup`/`lossless_setup`/`publisher`/`subscriber`), yeni `ring-lossless` dağıtım yolu (K imleç, üretici `joins` ≥ K bekler; tüm platformlar); wasm komutu Windows'ta (süreç satırı `serveslot-process-lossless`); CI adımı "Fan-out and Wasm"
- Sonraki adımın kullanacağı: pipeline/plugin hâlâ `#[cfg(unix)]` (main.rs `other_cmd`); 07a Setup/Listener düzeni
- Çalıştır: Actions "windows"
- Ölçüm: dağıtım 1 MB K=4: kayıpsız konu 34214 MB/s / AF_UNIX 9900 (3,5×, CPU/GB %27), gRPC 2256 (run 47698831699, EPYC 9V74); Wasm: target-cpu=native wasmtime'dan 1,8–4,4× hızlı, taban derleme denk (run 47702022004, EPYC 9V45) (results/2026-12-06-x86-win-{dagitim,dagitim-buf,wasm}.json)
- Karar: D-044; 07b → 07b/07c bölündü
- Açık: servis denetimi v3 geri alma: ilk "runtime 2" pid'i sorguda ölü çıkıyor (geri alma doğru); denetim artık canlı v2 bekler ve tüm v2 başlangıçlarını kaydeder (`rt_v2_starts_after_v3`) — kısa ömürlü v2'nin nedeni 07c'de incelenecek; dağıtımda K=2 düşüşü açıklanmadı
