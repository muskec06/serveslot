# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** Faz 9 kapı kararı ve Faz 10 seçimi (kullanıcı: devam / yön değiştir / dur; EPYC 7763 4 MB C CPU istisnası, D-111).
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-13 faz-9 faz sonu](reports/2026-12-13-faz-9-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074), Faz 7 masaüstü akışı (kapı geçti 2026-12-10, D-082), Faz 8 güvenlik (kapı geçti 2026-12-12, D-100)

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
| 8 | Güvenlik denetimi ve sertleştirme | 22 | tamam |
| 9 | Kopyasız SDK API'si | 9 | kapı 4/5, karar kullanıcıda |

## Faz 9

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-olcum-tabani](steps/faz-9/01-olcum-tabani.md) | tamam | (76ca313, 156eff7) |
| [02-rust-odunc-api](steps/faz-9/02-rust-odunc-api.md) | tamam | (c706f40, f53d7a9) |
| [02b-intel-1mb-yerinde](steps/faz-9/02b-intel-1mb-yerinde.md) | tamam | (6180ac0, e78119e) |
| [03-c-odunc-api](steps/faz-9/03-c-odunc-api.md) | tamam | (f1f66d3, a4ca004, a04c17e) |
| [04-python-odunc-api](steps/faz-9/04-python-odunc-api.md) | tamam | (428a3da, 6c9ff63) |
| [05-gomulu-host-odunc](steps/faz-9/05-gomulu-host-odunc.md) | tamam | (b31d460, ae29f69) |
| [06a-kopyasiz-zincir](steps/faz-9/06a-kopyasiz-zincir.md) | tamam | (9e17b4d, 0a94329) |
| [06b-buyuk-kayit-kiyas](steps/faz-9/06b-buyuk-kayit-kiyas.md) | tamam | (4b00773, e642418) |
| [07-faz9-kapisi](steps/faz-9/07-faz9-kapisi.md) | tamam (kapı 4/5) | (19c549b, 1b80219) |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)
- Kayıplı girişte aktarıcının kareyi yerinde okuması: yavaş okuyucuda (TSan) karelerin çoğu yırtık atılır; `recv_with` önce denetimli kopya alır (92bcc5f)
- Intel'de 1 MB yerinde okumayı hızlandırmak için `commit`te `cldemote` (yayıncı CPU ~3×) ve `borrow`da kaydın tamamına `prefetcht1` (kazanç yok, 2 MB'ta kötü) alınmadı (results/2026-12-12-x86-xeon-yerel-1mb-vektor.json)

## Devir notları (son 3)

### faz-9/07-faz9-kapisi — tamam, kapı 4/5 (1b80219)
- Ne var: scripts/gate_faz9.py (5 ölçüt, Faz 8 kapısını çağırır), collect_evidence.py iptal koşuları atlar; bench `rust-loan-call`; demo relay `recv_with` (kayıpsızda yerinde, kayıplıda denetimli kopya); demo soak öldürmeyi bir kez yeniler; sanitize.sh `SERVESLOT_SANITIZER` (demo testi 250 kare/sn)
- Sonraki adımın kullanacağı: `python3 scripts/collect_evidence.py --sha <commit> --dir <d>` → `gate_faz9.py --evidence <d>`
- Çalıştır: `python3 scripts/gate_faz9.py --evidence <klasör> --out results/<tarih>-gate-faz9.json`
- Ölçüm (19c549b, CI): ödünç/soket 1 MB Rust 6,39× / 4,41×, C 5,27× / 3,28× (EPYC 7763 / arm64); 2 sa soak RSS 5156→5172 KB x86, 4468→4490 arm64; fuzz 5×30 dk bulgu yok; embedded soak 479 öldürme, 0 kaçırma (results/2026-12-13-gate-faz9.json, -kapi9-*.json)
- Karar: D-110, D-111
- Açık/sorun: ölçüt 2'de EPYC 7763 4 MB C CPU 0,605 > 0,6 (istisna kullanıcıda); C 4 MB/soket bu koşuda 2,71×; Python ≥3× açık (D-109)

### faz-9/06b-buyuk-kayit-kiyas — tamam (4b00773, e642418)
- Ne var: scripts/kiyas_bench.py (ipc: soket/gRPC/halka, wasm: Extism, sdk: zero_copy_bench, docker: docker_compare `--size 1048576`; özet + 3× hedefi), zc.py `touch-copy`/`touch-inplace` + Python soket (CRC-32 her bayta), zero_copy.rs `python-touch-*`, `socket-python`; CI zero-copy işinde kıyas adımı; BENCHMARKS/README/PROJECT ölçülen sayılarla
- Sonraki adımın kullanacağı: `results/2026-12-13-{x86-epyc7763,arm64}-buyuk-kiyas.json` `summary` (kapı 07)
- Çalıştır: `python3 scripts/kiyas_bench.py --reps 3 --docker --out <dosya>`
- Ölçüm (CI, 3 tekrar, 1–4 MB; EPYC 7763 / arm64): ödünç/soket Rust 5,72/3,34 · 4,28/4,21, C 5,51/3,09 · 3,12/3,06; halka/gRPC 7,9–22×; Extism'in 8–18×'i; Python CRC 1,34–1,48× (CPU 0,60–0,67); Docker açılış 15–20/170–212 ms, RSS 22–23/159 MB
- Karar: D-109
- Açık/sorun: Python ≥3× hedefi tutmaz (darboğaz CRC-32, gerekçeli açık); docker_compare artık arm64'te de derler; Intel (Xeon) örneği bu koşuda yok (CI makinesi rastgele, 02b)

### faz-9/06a-kopyasiz-zincir — tamam (9e17b4d, 0a94329)
- Ne var: invert.c `invert_to` + `ssp_recv_begin`/`ssp_send_begin` (yırtık kare `ssp_send_abort`), posterize.py `borrow`/`loan` (translate için bir okuma kopyası kalır), chain.py C ABI ödünç bağları, desktop_bench.py sürücüsü kareyi yuvaya yazar ve yalnız başlığı okur (soket yolu aynı); adım 06 → 06a/06b
- Sonraki adımın kullanacağı: `python3 scripts/desktop_bench.py --bin target/release`; 06b için zero_copy_bench.py ve serveslot-bench
- Çalıştır: `python3 scripts/desktop_bench.py --bin target/release --seconds 15 --out <dosya>`
- Ölçüm (CI, 1080p aşırı yük, kayıpsız/soket): Xeon 6975P 736/578 kare/sn (1,27×), CPU 2,55/4,75 ms/kare; EPYC 9V74 684/662 (1,03×), CPU 2,41/4,01; arm64 999/586 (1,71×, sürücü 1000/sn sınırında), CPU 2,04/4,26; 0 kayıp; gate_faz7 ölçütü üçünde geçer (results/2026-12-13-{x86-xeon6975p,x86-epyc9v74,arm64}-kopyasiz-zincir.json)
- Karar: D-108
- Açık/sorun: aşırı yükte kayıpsız gecikme p50 20,8–24,1 ms (soket 4,5–5,4): kareler halkalarda bekler; AMD'de verim üstünlüğü küçük (Python aşaması translate kopyası); EPYC 7763 örneği yok (CI makinesi rastgele)
