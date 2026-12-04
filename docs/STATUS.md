# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-0/02-kiyas-duzenegi
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** yok
**Tamamlanan fazlar:** yok

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 6 | aktif |
| 1 | Linux sunucu ve masaüstü ürünü | — | bekliyor |
| 2 | macOS | — | bekliyor |
| 3 | Windows | — | bekliyor |

## Faz 0

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-iskelet](steps/faz-0/01-iskelet.md) | tamam | ba08387 |
| [02-kiyas-duzenegi](steps/faz-0/02-kiyas-duzenegi.md) | bekliyor | |
| [03-kiyas-rakipler](steps/faz-0/03-kiyas-rakipler.md) | bekliyor | |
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
