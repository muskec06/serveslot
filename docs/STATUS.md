# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-0/04-sunucu-kipi
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-04 faz-0 ara](reports/2026-12-04-faz-0-ara.md)
**Tamamlanan fazlar:** yok

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 8 | aktif |
| 1 | Linux sunucu ve masaüstü ürünü | — | bekliyor |
| 2 | macOS | — | bekliyor |
| 3 | Windows | — | bekliyor |

## Faz 0

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-iskelet](steps/faz-0/01-iskelet.md) | tamam | ba08387 |
| [02-kiyas-duzenegi](steps/faz-0/02-kiyas-duzenegi.md) | tamam | 0036f81 |
| [03a-kiyas-grpc](steps/faz-0/03a-kiyas-grpc.md) | tamam | 056a0b6 |
| [03b-kiyas-wasm](steps/faz-0/03b-kiyas-wasm.md) | tamam | 9f97cc9 |
| [03c-kiyas-docker](steps/faz-0/03c-kiyas-docker.md) | tamam | abfe1ad |
| [04-sunucu-kipi](steps/faz-0/04-sunucu-kipi.md) | bekliyor | |
| [05-gomulu-kip](steps/faz-0/05-gomulu-kip.md) | bekliyor | |
| [06-faz0-kapisi](steps/faz-0/06-faz0-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Yok. Kullanıcı kararları devretti (2026-12-04). Lisans/yayın sonra (D-001); ad kapıda (D-009).

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-0/03a-kiyas-grpc — tamam (056a0b6)
- Ne var: hostslot-bench/src/grpc.rs (`GrpcServer`, `GrpcClient`), build.rs (protoc'suz kod üretimi), `Path::GrpcUnary/GrpcStream`, `Producer::finish`, scripts/bench_rakip.sh. 03 adımı 03a/03b/03c'ye bölündü.
- Sonraki adımın kullanacağı: yeni rakip = `Path` + `Producer`/`Consumer` kolu; `--paths` ile seçilir
- Çalıştır: `bash scripts/bench_rakip.sh` (~4.5 dk)
- Ölçüm (results/2026-12-04-x86-rakip-kiyas.json, aynı VM, azami hız medyan): Edgeslot halkası gRPC akışına göre 4K'da ~8 kat (6.2 vs 0.76 GB/s), 64K ~5 kat, 1M ~4.8 kat, 4M ~2 kat (shm-inplace ~4 kat); CPU/GB 3–10 kat az. Tekli gRPC 4K'da 32 MB/s (~130 µs/çağrı), 10k kayıt/s'ye çıkamıyor. Sabit hız p50: 1M'de halka 0.2 ms vs gRPC ~1 ms.
- Üstün olmayan: 4M'de RSS halka 36–40 MB vs gRPC 10–17 MB (akış üreticisi azami yükte 49 MB); azami yükte 4M p50 halkada 5.6 ms vs tekli gRPC 2.7 ms (kuyruk derinliği). Bu oturumda 4M ölçümleri 02'den gürültülü (VM).
- Karar: D-008. Açık: Docker 03c'de; dockerd bu makinede elle başlatılabiliyor (cgroup v1).

### faz-0/03b-kiyas-wasm — tamam (9f97cc9)
- Ne var: hostslot-bench `wasm` alt komutu (src/wasm.rs: `Raw`, `Ext`, `in_process`), src/filter_fn.rs (native+konuk ortak), guest/ (raw, extism; workspace dışı), scripts/bench_wasm.sh, `HOSTSLOT_BENCH_WORK=filter`
- Çalıştır: `bash scripts/bench_wasm.sh` (~8 dk, iki native derleme dahil)
- Ölçüm (results/2026-12-04-x86-wasm-kiyas{,-cpu-native}.json, aynı VM): hesap 64K: native temel 3.3 µs, native AVX 1.7, wasmtime 2.6, Extism 88 µs (PDK girdiyi host çağrılarıyla okuyor, ~750 MB/s tavan). wasmtime kopya giriş/çıkış 4M'de +0.64 ms. Süreç dışı eklenti (shm-inplace) 4M'de 0.59 ms/kayıt vs wasmtime-full 0.90; 4K'da 1.3 µs vs 0.38 (WASM önde).
- Üstün olmayan: x86-64 temel native, wasmtime simd128'den hızlı değil; 4K–64K'da süreç içi WASM çağrısı süreç dışı eklentiden ucuz. Süreç yolu üretici doldurma+checksum da içeriyor (bire bir aynı iş değil, notta yazılı).
- Karar: D-009 (ad), D-010. Ara rapor yazıldı. Eski devir notu docs/history/faz-0.md'ye taşındı.

### faz-0/03c-kiyas-docker — tamam (abfe1ad)
- Ne var: crates/hostslot-stage (src/sink; bus veya `--socket`), scripts/docker_compare.py (statik derleme, scratch imaj, dockerd'yi gerekirse başlatır)
- Sonraki adımın kullanacağı: `hostslot-stage` iki aşamalı zincir; statik ikililer target/static/
- Çalıştır: `sudo python3 scripts/docker_compare.py --out results/<tarih>-x86-docker-kiyas.json` (~40 sn)
- Ölçüm (results/2026-12-04-x86-docker-kiyas.json, aynı VM, 64 KB × 1000/s, 3 tekrar medyan): ilk kayda 5.7 vs 297 ms; toplam RSS 5.6 vs 190 MB (daemon'sız konteynerler 24.7 MB; daemon'lar boşta 153 MB); CPU 0.050 vs 0.065 s/s.
- Üstün olmayan: bu yükte gecikme eşit (p50 45 vs 47 µs, p99 128 vs 145). Docker tarafı soket kullanıyor (konteynerlerde shm denenmedi). Podman yok: ölçülmedi.
- Açık: dockerd bu makinede cgroup v1 ile elle başlıyor; betik kendisi başlatıyor.
