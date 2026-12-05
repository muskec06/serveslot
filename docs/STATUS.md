# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-1/09-belgeler (02–04, 06b, 07b ertelendi, D-015)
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
| [06a-paket-geri-alma](steps/faz-1/06a-paket-geri-alma.md) | tamam | da24144 |
| [06b-kendini-guncelleme](steps/faz-1/06b-kendini-guncelleme.md) | ertelendi | E-5, D-015 |
| [07a-medya-hatti-olcum](steps/faz-1/07a-medya-hatti-olcum.md) | tamam | d3f1e38 |
| [07b-medya-hatti-serveslotd](steps/faz-1/07b-medya-hatti-serveslotd.md) | ertelendi | E-1, E-2 |
| [08-cgroup-v2-olcum](steps/faz-1/08-cgroup-v2-olcum.md) | tamam | 7742db2 |
| [09-belgeler](steps/faz-1/09-belgeler.md) | bekliyor | |
| [10-faz1-kapisi](steps/faz-1/10-faz1-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- GitHub repo adını `hostslot` → `serveslot` yapmak (Settings → General → Repository name); oturum proxy'si repo ayarı yazamıyor (D-014). Eski adres yönlendirir.
- Edgeslot'ta etkin oturum varken çekirdek istekleri (docs/plans/edgeslot-istekleri.md) bekliyor; eşgüdüm kullanıcıda.
- Kararlar devredildi (2026-12-04). Lisans/yayın sonra (D-001); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-1/06a-paket-geri-alma — tamam (da24144)
- Ne var: crates/serveslotd/src/package.rs (`command`: keygen/pack/inspect/unpack/install; DEFAULT_ROOT /var/lib/serveslot/slots, DEFAULT_TRUST_DIR /etc/serveslot/trusted); tests/package.rs; systemd_check.py paket + geri alma; docs/SERVER.md "Packages and rollback"
- Çalıştır: `cargo test -p serveslotd --test package`, `sudo python3 scripts/systemd_check.py` (12/12)
- Ölçüm: results/2026-12-04-x86-systemd-paket.json (Xeon 4 vCPU, cgroup v1 VM; systemd 255 kapta): 12/12, kötü v2 geri alındı (`crashed (Code(3))`), READY 57 ms
- Karar: D-017. 06 bölündü: 06b (kendini güncelleme) Edgeslot E-5'i bekliyor (selfupdate `edgeslotd` adını sabit kodluyor).
- Açık: systemd_check imajı yerelde varsa yeniden kurmuyor (Docker Hub 429).

### faz-1/07a-medya-hatti-olcum — tamam (d3f1e38)
- Ne var: crates/serveslot-bench/src/pipeline.rs (`pipeline`, `pipe-sink/filter/src` süreçleri); paths.rs `Producer::send_with`; tests/quick.rs hat testi; README tablosu
- Çalıştır: `target/release/serveslot-bench pipeline --out results/<tarih>-x86-medya-hatti.json` (~6 dk)
- Ölçüm (results/2026-12-04-x86-medya-hatti.json, Xeon 4 vCPU VM): CPU ms/çerçeve halka 13.7, soket 16.3, gRPC 24.7–26.6, yerinde 13.0; 30 fps p50 13.8/14.3/18.7–24.0 ms; en yüksek hız 84–88 vs 79 fps
- Karar: 07 bölündü; 07b (serveslotd altında) E-1/E-2'yi bekliyor. Ara rapor: docs/reports/2026-12-05-faz-1-ara.md
- Açık: en yüksek hızda halka gecikmesi (~185 ms) kuyruk derinliği (8 yuva); iş işlem ağırlıklı.

### faz-1/08-cgroup-v2-olcum — tamam (7742db2)
- Ne var: scripts/cgroup_v2_check.py (qemu + Debian 13 bulut imajı, cloud-init), scripts/vm/cgroup_v2_test.sh (VM içi denetimler); serveslot-stage `hog`, `spin`
- Çalıştır: `sudo python3 scripts/cgroup_v2_check.py --out results/<tarih>-x86-cgroup-v2.json` (~70 s VM; qemu-system-x86, qemu-utils, genisoimage gerekir)
- Ölçüm (results/2026-12-05-x86-cgroup-v2.json; VM: systemd 257, cgroup2, TCG): 14/14; memory.max 32 MiB, cpu.max 20000/100000, spin %20.3, hog 5 OOM öldürmesi, diğerleri aynı pid
- Karar: D-018 (VM ile işlevsel denetim; zamanlama yok). Çıplak makine kapı ölçümü: ölçülmedi (çıplak makine yok).
- Açık: serial-getty ttyS0'ı kapatıyor (SIGHUP) → cloud-init'te maskeleniyor.

