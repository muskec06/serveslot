# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-1/04 (E-3) ve 06b (E-5) Edgeslot oturumundaki çekirdek işine bağlı; istekler docs/plans/edgeslot-istekleri.md'de. Gelene kadar 10b hazırlığı (kapıya serveslotd medya hattı).
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| [04-edgeslot-gunluk-kancasi](steps/faz-1/04-edgeslot-gunluk-kancasi.md) | ertelendi | D-015 |
| [05-sdk-c-python](steps/faz-1/05-sdk-c-python.md) | tamam | e327e30 |
| [06a-paket-geri-alma](steps/faz-1/06a-paket-geri-alma.md) | tamam | da24144 |
| [06b-kendini-guncelleme](steps/faz-1/06b-kendini-guncelleme.md) | ertelendi | E-5, D-015 |
| [07a-medya-hatti-olcum](steps/faz-1/07a-medya-hatti-olcum.md) | tamam | d3f1e38 |
| [07c-dagitim-olcum](steps/faz-1/07c-dagitim-olcum.md) | tamam | 642d5ae |
| [07b-medya-hatti-serveslotd](steps/faz-1/07b-medya-hatti-serveslotd.md) | tamam | 3d853d6 |
| [08-cgroup-v2-olcum](steps/faz-1/08-cgroup-v2-olcum.md) | tamam | 7742db2 |
| [09-belgeler](steps/faz-1/09-belgeler.md) | tamam | 7061632 |
| [10a-faz1-ara-kapi](steps/faz-1/10a-faz1-ara-kapi.md) | tamam | 802e5da |
| [10b-faz1-kapisi](steps/faz-1/10b-faz1-kapisi.md) | bekliyor | 04, 06b, 07b sonrası |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Edgeslot ayrı sohbette sürüyor: dal serveslot/e1-e2a (E-1, E-2; protokol 4) main'e birleştirilmeli (D-021); E-3 (günlük kancası) ve E-5 (selfupdate parametreleri) o oturumdan istenmeli.
- Faz 2 (macOS) için deneme makinesi: Mac (Remote Control) ya da ücretli CI (docs/plans/faz-2-taslak.md).
- Kararlar devredildi (2026-12-04). Lisans/yayın sonra (D-001); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-1/07b-medya-hatti-serveslotd — tamam (3d853d6)
- Ne var: crates/serveslot-bench/src/plugin.rs (`plugin-src/filter/sink`, kayıpsız konu, yerinde okuma); scripts/media_serveslotd.py; tests/media_plugins.rs; rapor docs/reports/2026-12-05-faz-1-ara-2.md
- Sonraki adımın kullanacağı: `python3 scripts/media_serveslotd.py --out ...` satırı `serveslotd-lossless` (10b ölçüt 5)
- Çalıştır: `python3 scripts/media_serveslotd.py --out results/<tarih>-x86-medya-serveslotd.json` (~8 dk)
- Ölçüm (results/2026-12-05-x86-medya-serveslotd.json, Xeon 4 vCPU VM, aynı koşu): serveslotd 72.1 fps / 16.3 CPU ms/çerçeve / 30 fps p50 15.7 ms; doğrudan kayıpsız 71.0 / 16.1 / 15.8; soket 64.0 / 19.8 / 19.0
- Karar: yok (daemon+sanal alan ek maliyeti gürültü içinde).
- Açık: CPU ölçüm yöntemi farklı (/proc penceresi vs getrusage); VM bugün 07a'dan yavaş.

### faz-1/03-edgeslot-kopyasiz-okuma — tamam (83ab61b)
- Ne var: Edgeslot dalı 5b5d614+06b72dc (protokol 4: `lossless`, sinyal sayfasında imleçler, `recv_with`/`try_recv_with`, `release_cursor`; protokol 3 eklentiler kayıplı); bench yolu `edgeslot-lossless`; stage `--copy`; tests/large.rs kayıpsız testi; gate ölçüt 7–8 gerçek
- Sonraki adımın kullanacağı: manifest `lossless = true`, `Subscriber::recv_with(|&[u8]| ..)`, `Publisher::set_send_timeout`
- Çalıştır: `python3 scripts/large_records.py --out results/<tarih>-x86-kayipsiz.json` (~5 dk)
- Ölçüm (Xeon 4 vCPU VM): 4 MB SDK kayıpsız yerinde 11 065 MB/s ≥ elle shm-inplace 10 231, halka 6 269, soket 3 999 (ipc-kayipsiz.json); serveslotd altında 4 MiB×400/s kayıpsız 0 kayıp, kayıplı 1 014 (kayipsiz.json)
- Karar: D-022. Bayt bayt tarayan tüketicide yerinde okuma kopyadan yavaş (940 vs 1 327 MB/s); iki okuma kipi de kalır.
- Açık: C/Python SDK protokol 3 (kayıplı); sdks testi i686'da bir kez takıldı (bilinen, yeniden üretilmedi).

### faz-1/02-edgeslot-buyuk-kayit — tamam (8a525e5)
- Ne var: Edgeslot dalı serveslot/e1-e2a 264a990 (MAX_RECORD_SIZE 64 MiB, yayıncıda `capacity`, halka ≤1 GiB; check OK); Serveslot rev o commit; tests/large.rs (4 MiB serveslotd altında); scripts/large_records.py
- Çalıştır: `python3 scripts/large_records.py --out results/<tarih>-x86-buyuk-kayit.json` (~1.5 dk)
- Ölçüm (results/2026-12-05-x86-buyuk-kayit.json, Xeon 4 vCPU VM): serveslotd halkası soketten ~%20 az CPU (1 MiB 400/s: 38.8 vs 48.6 %), p99 0.46 vs 0.98 ms; 4 MiB 400/s'de tüketici yetişemiyor → halka 703 kayıt kaybetti, soket kaybetmedi
- Karar: D-021 (Edgeslot dalı; main'e birleştirme Edgeslot tarafında). E-2 kayıpsız kip ürün için şart.
- Açık: dal Edgeslot main'e birleşmedi.

