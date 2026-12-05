# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** Edgeslot E-1/E-2 bekleniyor → faz-1/02 (sonra 03, 04, 06b, 07b, 10b). Çekirdeksiz adım kalmadı.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-04 faz-0 faz sonu](reports/2026-12-04-faz-0-faz-sonu.md)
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
| [02-edgeslot-buyuk-kayit](steps/faz-1/02-edgeslot-buyuk-kayit.md) | ertelendi | D-015 |
| [03-edgeslot-kopyasiz-okuma](steps/faz-1/03-edgeslot-kopyasiz-okuma.md) | ertelendi | D-015 |
| [04-edgeslot-gunluk-kancasi](steps/faz-1/04-edgeslot-gunluk-kancasi.md) | ertelendi | D-015 |
| [05-sdk-c-python](steps/faz-1/05-sdk-c-python.md) | tamam | e327e30 |
| [06a-paket-geri-alma](steps/faz-1/06a-paket-geri-alma.md) | tamam | da24144 |
| [06b-kendini-guncelleme](steps/faz-1/06b-kendini-guncelleme.md) | ertelendi | E-5, D-015 |
| [07a-medya-hatti-olcum](steps/faz-1/07a-medya-hatti-olcum.md) | tamam | d3f1e38 |
| [07b-medya-hatti-serveslotd](steps/faz-1/07b-medya-hatti-serveslotd.md) | ertelendi | E-1, E-2 |
| [08-cgroup-v2-olcum](steps/faz-1/08-cgroup-v2-olcum.md) | tamam | 7742db2 |
| [09-belgeler](steps/faz-1/09-belgeler.md) | tamam | 7061632 |
| [10a-faz1-ara-kapi](steps/faz-1/10a-faz1-ara-kapi.md) | tamam | 802e5da |
| [10b-faz1-kapisi](steps/faz-1/10b-faz1-kapisi.md) | bekliyor | 02–04, 06b, 07b sonrası |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- GitHub repo adını `hostslot` → `serveslot` yapmak (Settings → General → Repository name); oturum proxy'si repo ayarı yazamıyor (D-014). Eski adres yönlendirir.
- Edgeslot çekirdek istekleri E-1..E-5 (docs/plans/edgeslot-istekleri.md): Edgeslot'ta başka oturum etkin; ya o oturuma sıraya alınmalı ya da bu oturuma çekirdekte çalışma izni verilmeli. Kalan tüm Faz 1 adımları buna bağlı.
- Faz 2 (macOS) için deneme makinesi: Mac (Remote Control) ya da ücretli CI (docs/plans/faz-2-taslak.md).
- Kararlar devredildi (2026-12-04). Lisans/yayın sonra (D-001); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-1/08-cgroup-v2-olcum — tamam (7742db2)
- Ne var: scripts/cgroup_v2_check.py (qemu + Debian 13 bulut imajı, cloud-init), scripts/vm/cgroup_v2_test.sh (VM içi denetimler); serveslot-stage `hog`, `spin`
- Çalıştır: `sudo python3 scripts/cgroup_v2_check.py --out results/<tarih>-x86-cgroup-v2.json` (~70 s VM; qemu-system-x86, qemu-utils, genisoimage gerekir)
- Ölçüm (results/2026-12-05-x86-cgroup-v2.json; VM: systemd 257, cgroup2, TCG): 14/14; memory.max 32 MiB, cpu.max 20000/100000, spin %20.3, hog 5 OOM öldürmesi, diğerleri aynı pid
- Karar: D-018 (VM ile işlevsel denetim; zamanlama yok). Çıplak makine kapı ölçümü: ölçülmedi (çıplak makine yok).
- Açık: serial-getty ttyS0'ı kapatıyor (SIGHUP) → cloud-init'te maskeleniyor.

### faz-1/09-belgeler — tamam (7061632)
- Ne var: docs/PLUGINS.md, docs/EMBEDDING.md, docs/BENCHMARKS.md (tüm sayılar kaynak dosyalı + "Not measured"); examples/embedding/app.c; scripts/doc_check.py (`<!-- doc-check expect=.. -->` blokları temiz klonda)
- Sonraki adımın kullanacağı: `python3 scripts/doc_check.py` (kapıda bir ölçüt olabilir)
- Çalıştır: `python3 scripts/doc_check.py` (3/3)
- Karar: belgeler İngilizce; manifest başvurusu Edgeslot docs/MANIFEST.md'ye yönlendirilir (kopya yok).
- Açık: sdk_path.sh artık sembolik bağdan çağrılabiliyor (readlink -f).

### faz-1/10a-faz1-ara-kapi — tamam (802e5da)
- Ne var: scripts/gate_faz1.py (8 ölçüt; çekirdeğe bağlı olanlar "pending"); docs/steps/faz-1/10b; docs/plans/faz-2-taslak.md; rapor docs/reports/2026-12-05-faz-1-ara-kapi.md
- Çalıştır: `sudo python3 scripts/gate_faz1.py` (~25 dk)
- Ölçüm (results/2026-12-05-x86-gate-faz1.json, Xeon 4 vCPU VM): 6 PASS, 2 PENDING (E-1, E-2); medya hattı halka 14.5 / soket 16.0 / gRPC 23.4–27.3 CPU ms/çerçeve
- Karar: D-019 (kapı 10a/10b; Faz 2 başlamaz).
- Açık: halka–soket farkı dar (~%10); ölçüt kırılgan olabilir.

