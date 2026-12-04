# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-0/03a-kiyas-grpc
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** yok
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
| [03a-kiyas-grpc](steps/faz-0/03a-kiyas-grpc.md) | bekliyor | |
| [03b-kiyas-wasm](steps/faz-0/03b-kiyas-wasm.md) | bekliyor | |
| [03c-kiyas-docker](steps/faz-0/03c-kiyas-docker.md) | bekliyor | |
| [04-sunucu-kipi](steps/faz-0/04-sunucu-kipi.md) | bekliyor | |
| [05-gomulu-kip](steps/faz-0/05-gomulu-kip.md) | bekliyor | |
| [06-faz0-kapisi](steps/faz-0/06-faz0-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Yok şimdilik. Lisans ve yayın kararı sonra (D-001); marka/alan adı araması kullanıcıda (D-002).

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-0/01-iskelet — tamam (ba08387)
- Ne var: Cargo workspace; crates/hostslotd (lib: `server_config`, `check`, `start`, `run`; ikili `hostslotd check|run`), crates/hostslot-bench (boş iskelet), tests/smoke.rs (iki eklentili zincir, öldürülen yalnız kendisi yeniden başlar)
- Sonraki adımın kullanacağı: `hostslotd::start(dir, Config) -> (Supervisor, warnings)`; demo ikilileri `hostslot-demo-source/sink` (8 baytlık `demo/count`)
- Çalıştır: `bash scripts/check.sh`
- Ölçüm: yok
- Karar: D-006 (git CLI ile çekme; demo eklentiler hostslotd paketinde). Edgeslot rev 67939ab1 sabit.
- Açık/sorun: Edgeslot API'sinde eksik yok (run döngüsü main.rs'te, lib'de değil; hostslotd kendi döngüsünü kopyaladı — ileride Edgeslot'a `run_loop` taşınabilir). Self-update (`--runtime-root`) sarılmadı. Yerel rustc 1.97; Edgeslot 1.100.1'e sabitli ama rust-version 1.80, sorun yok.

### faz-0/02-kiyas-duzenegi — tamam (0036f81)
- Ne var: crates/hostslot-bench (paths.rs: `Path`, `Producer`, `Consumer`; sys.rs: getrusage/futex), scripts/bench_ipc.sh, tests/quick.rs
- Sonraki adımın kullanacağı: `Path` enum'a yeni yol + `Producer::send`/`Consumer::recv`; kayıt biçimi `seq|stamp|gövde`, JSON `points[]`
- Çalıştır: `bash scripts/bench_ipc.sh` (~2.5 dk)
- Ölçüm (results/2026-12-04-x86-ipc-kiyas.json, Xeon 2.3 GHz 4 vCPU VM, medyan, azami hız): 4K halka 6.4–6.5 GB/s, en iyi std (pipe) 3.0; 64K ring-copy 13.6 / seqpacket 7.8; 1M 12.6 / stream 5.9; 4M shm-inplace 16.7, Edgeslot halkası 7.6–7.8, stream 4.0. CPU/GB halkada 2–4 kat az.
- Üstün olmayan: sabit hızda (4K–64K) CPU ve p50 hepsinde eşit (uyanma baskın); azami yükte halkanın p50'si 1M/4M'de soketten kötü (8 yuvalık kuyruk derinliği); 4M'de RSS 35–39 MB vs 6 MB; `send_with` (yerinde doldurma) 64K–1M'de ring-copy'den yavaş, nedeni araştırılmadı; VM gürültüsü min–maks ±%30.
- Karar: D-007. Açık (Edgeslot'ta yapılacak): manifest kayıt sınırı 64 KB; yerinde okuma (kopyasız) API'si yok; halka kayıplı, geri basınç yok. Kopyasız okuma 4M'de 2.2 kat fark ediyor.
