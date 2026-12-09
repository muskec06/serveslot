# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-7/01b C ve Python eklenti SDK'larında kayıpsız konular.
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-09 faz-6 faz sonu](reports/2026-12-09-faz-6-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074)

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
| 7 | Masaüstü akışı ve gömülü kip uyandırıcıları | 6 | aktif |

## Faz 7

| Adım | Durum | Commit |
| --- | --- | --- |
| [01a-kayipsiz-gomulu-host](steps/faz-7/01a-kayipsiz-gomulu-host.md) | tamam | (bu commit) |
| [01b-sdk-kayipsiz](steps/faz-7/01b-sdk-kayipsiz.md) | bekliyor | |
| [01c-kayipsiz-kiyas](steps/faz-7/01c-kayipsiz-kiyas.md) | bekliyor | |
| [02-macos-gomulu-uyandirici](steps/faz-7/02-macos-gomulu-uyandirici.md) | bekliyor | |
| [03-windows-gomulu-uyandirici](steps/faz-7/03-windows-gomulu-uyandirici.md) | bekliyor | |
| [04-faz7-kapisi](steps/faz-7/04-faz7-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-7/01a-kayipsiz-gomulu-host — tamam (bu commit)
- Ne var: serveslot-core bus.rs (`AppFlow`, `APP_CURSOR`, `Bus::with_app`), `Config::app`; serveslot lib.rs (`HostBuilder::lossless`, uygulama okuyucu yuvası, ikinci okuyucu reddi), sdk `cursor_in_use`; ffi.rs (`serveslot_start_lossless`, `serveslot_publisher_set_timeout`, `serveslot_publish` → 1); serveslot.h; EMBEDDING.md "Lossless topics"
- Sonraki adımın kullanacağı: lossless protokol sdk ring.rs'de (`scan`/`wait_room`, katılma `joins`, imleç 0 = boş, `next+1` yazılır); C/Python SDK şu an lossless konuyu kayıplı okur/yazar
- Çalıştır: `cargo test -p serveslot --test embedded lossless`
- Ölçüm: yok (kıyas 01c'de)
- Karar: D-076; adım 01 → 01a/01b/01c bölündü (C/Python SDK'ları kayıpsız değil)
- Açık/sorun: yok

### faz-6/06-faz6-kapisi — tamam (be1071b)
- Ne var: scripts/gate_faz6.py (6 ölçüt, Faz 5 kapısını aynı kanıtla çalıştırır); embedded_soak.py `--churn` (20 ms'de bir paket kur/kaldır, RSS düzleşmeli); gömülü `Host` sync cevabını durum güncellendikten sonra verir (install/remove bayat durum yarışı; 20 döngülü test)
- Çalıştır: `python3 scripts/gate_faz6.py --evidence <CI artefakt klasörü> --out results/<tarih>-gate-faz6.json`
- Ölçüm: 6/6 iki mimaride, CI run 48291343519 (be1071b) + fuzz 48254053038 ve rc.3 taslağı 48254056454 (abe3471, çekirdek aynı); gömülü 2 sa 478 öldürme, 120 paket döngüsü, hata 0; churn ~11 bin döngüde RSS +8/+16 KB; results/2026-12-09-gate-faz6.json, results/2026-12-09-*-kapi6-*.json
- Karar: D-073 (gömülü RSS ölçütü + churn), D-074 (kapı geçti)
- Açık/sorun: ilk 2 saatlik koşu yarışı yakaladı (10 ve 30 dk koşular yakalamamıştı); macOS/Windows gömülü kip yoklamada

### faz-6/05-bosta-maliyet — tamam (e8d90c6, düzeltme e502779)
- Ne var: serveslotd ana döngüsü olaylarla uyanır (lib.rs `wake::Wake`: SIGCHLD/SIGTERM/SIGINT öz-borusu + durum soketi poll'u, en çok `IDLE_MAX` 1 sn); `Supervisor::next_wakeup(soon)` (geri çekilme, kararlılık süresi, toplanan grup; Linux dışında hep yakın); `ControlSocket::fd`; scripts/idle_cost.py (10 boşta eklenti, uyanma/CPU/RSS + 20 sn SIGSTOP/SIGCONT); linux.yml `idle-cost` (kullanıcı + sistem)
- Çalıştır: `python3 scripts/idle_cost.py` (root ile sistem kipi)
- Ölçüm: serveslotd boşta 19,9 → 1,0 uyanma/sn (önceki sürüm, root, yerel kapsayıcı), CPU %0,017, RSS 3744–3816 KB x86 (Xeon 6975P-C), 3248–3252 KB arm64; eklenti uyanması 0; duraklatma sonrası yeniden başlatma yok; 4/4 koşu 7/7; CI run 48251206902; results/2026-12-09-{x86,arm64}-bosta-{kullanici,sistem}.json
- Karar: D-071 (bütçeler)
- Ek: gömülü `Host` de pidfd + istek borusu ile bekler (`platform::child::Waker`, D-072): boşta 193,6 → 1,0 uyanma/sn, CPU %0,85 → %0,05 (root, yerel kapsayıcı); `idle_cost.py --embedded`
- Açık/sorun: macOS/Windows gömülü kip 5 ms yoklamada; gerçek askıya alma (BOOTTIME) donanım ister, SIGSTOP benzetimi yapıldı
