# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-1/06-paket-geri-alma (02–04 ertelendi, D-015)
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| [06-paket-geri-alma](steps/faz-1/06-paket-geri-alma.md) | bekliyor | |
| [07-gercek-is-yuku](steps/faz-1/07-gercek-is-yuku.md) | bekliyor | |
| [08-cgroup-v2-olcum](steps/faz-1/08-cgroup-v2-olcum.md) | bekliyor | |
| [09-belgeler](steps/faz-1/09-belgeler.md) | bekliyor | |
| [10-faz1-kapisi](steps/faz-1/10-faz1-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- GitHub repo adını `hostslot` → `serveslot` yapmak (Settings → General → Repository name); oturum proxy'si repo ayarı yazamıyor (D-014). Eski adres yönlendirir.
- Edgeslot'ta etkin oturum varken çekirdek istekleri (docs/plans/edgeslot-istekleri.md) bekliyor; eşgüdüm kullanıcıda.
- Kararlar devredildi (2026-12-04). Lisans/yayın sonra (D-001); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-0/06-faz0-kapisi — tamam (8108664)
- Ne var: scripts/gate_faz0.py (IPC/gRPC/WASM kıyasları yeniden, 100 eklenti, systemd, gömülü kip), docs/steps/faz-1/ (10 adım), faz raporu
- Çalıştır: `sudo python3 scripts/gate_faz0.py` (~8 dk)
- Ölçüm (results/2026-12-04-x86-gate-faz0.json): ≥64 KB halka std IPC'den 1.8–6.9, gRPC'den 3.7–21 kat hızlı, CPU/GB 2–6 kat az; native AVX wasmtime'dan 1.1–1.8 kat (temel derleme 0.8–0.9); 100 eklenti READY 161 ms; systemd 9/9; gömülü kip 4 çöküşte ayakta.
- Karar: D-013 devam. Faz 0 tablosu ve notları docs/history/faz-0.md'de.
- Açık: kapı betiği WASM sonuç dosyalarını eziyordu, düzeltildi (yayımlanmış dosyalar git'ten geri alındı).

### faz-1/01-yeni-ad — tamam (283d92d)
- Ne var: crates/serveslotd, crates/serveslot, crates/serveslot-bench, crates/serveslot-stage; packaging/serveslotd.service; /var/lib/serveslot; SERVESLOT_STATE_DIR, SERVESLOT_BENCH_WORK; include/serveslot.h; demo ikilileri serveslot-demo-*
- Çalıştır: `bash scripts/check.sh` (12 test), `sudo python3 scripts/systemd_check.py` (9/9)
- Karar: D-014 Serveslot (Plugslot: .com kumar sitesine yönleniyor). Tarihî rapor/sonuçlar eski adla.
- Açık: GitHub repo adı değişmedi (proxy 403) → kullanıcıdan beklenen; yerel dizin /home/user/hostslot.

### faz-1/05-sdk-c-python — tamam (e327e30)
- Ne var: examples/polyglot/relay.{c,py}; crates/serveslot-stage/tests/polyglot.rs (Rust→C→Python→Rust, gövde denetimi + etiket); scripts/sdk_path.sh; C ABI v1 (ffi.rs: serveslot_last_error, serveslot_event, serveslot_abi_version/version, serveslot_lost); tests/c/abi.c (.so'ya bağlı C programı)
- Sonraki adımın kullanacağı: `serveslotd` lib (check/start/run); stage sink JSON'unda `bad`, `tags`
- Çalıştır: `cargo test -p serveslot-stage --test polyglot`, `cargo test -p serveslot`
- Karar: D-016 SDK dosyaları kopyalanmaz (sabit rev); ABI sürüm 1.
- Açık: Python eklentisi betiğini ve edgeslot.py'yi slot klasöründe tutmalı (Landlock); ölçüm yapılmadı (Python hızı ölçülmedi).

