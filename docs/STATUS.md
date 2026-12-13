# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-10/04 Faz 10 kapısı.
**Rapor sayacı:** 3/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-13 faz-9 faz sonu](reports/2026-12-13-faz-9-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074), Faz 7 masaüstü akışı (kapı geçti 2026-12-10, D-082), Faz 8 güvenlik (kapı geçti 2026-12-12, D-100), Faz 9 kopyasız SDK (kapı geçti 2026-12-13, istisnayla, D-112)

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
| 9 | Kopyasız SDK API'si | 9 | tamam |
| 10 | v0.1.0 yayın hazırlığı | 4 | aktif |

## Faz 10

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-changelog-ve-belge-tutarliligi](steps/faz-10/01-changelog-ve-belge-tutarliligi.md) | tamam | (5820057) |
| [02-belgeden-kurulum-dumani](steps/faz-10/02-belgeden-kurulum-dumani.md) | tamam | (bcaeddad, 098c48a) |
| [03-imzali-yayin-provasi](steps/faz-10/03-imzali-yayin-provasi.md) | tamam | (8acf06b, b11a083) |
| [04-faz10-kapisi](steps/faz-10/04-faz10-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)
- Kayıplı girişte aktarıcının kareyi yerinde okuması: yavaş okuyucuda (TSan) karelerin çoğu yırtık atılır; `recv_with` önce denetimli kopya alır (92bcc5f)
- Intel'de 1 MB yerinde okumayı hızlandırmak için `commit`te `cldemote` (yayıncı CPU ~3×) ve `borrow`da kaydın tamamına `prefetcht1` (kazanç yok, 2 MB'ta kötü) alınmadı (results/2026-12-12-x86-xeon-yerel-1mb-vektor.json)

## Devir notları (son 3)

### faz-10/03-imzali-yayin-provasi — tamam (8acf06b, b11a083)
- Ne var: scripts/release_rehearsal.py (her paket tek tek `verify-sums`; 1 bayt değişmiş paket, imzadan sonra değişmiş SUMS satırı, kapsam dışı (`--allow '*'`) ve güvenilmeyen anahtar reddedilmeli; JSON); release.yml `rehearse` girişi (koşuda üretilen atılık anahtar, artefakta girmez, taslak/kapı atlanır), gerçek anahtarla imzalı koşuda da aynı denetim; linux.yml package işi her push'ta koşar; docs/RELEASING.md (çevrimdışı anahtar, secret, prova, rc → sürüm, geri çekme, döndürme/iptal); release-keys README anahtarı yalnız `serveslotd` kapsamına daraltır
- Sonraki adımın kullanacağı: release koşusu artefaktı `linux-<arch>-a/meta/yayin-provasi-<arch>-a.json`
- Çalıştır: `gh workflow run release.yml -f tag=v0.1.0-rc.N -f rehearse=true`
- Ölçüm: 4/4 paket işi (x86_64 + aarch64, a/b) 3/3 paket doğrulandı, 8/8 denetim; yeniden üretilebilirlik 2/2, kurulum 10/10; taslak yok (results/2026-12-13-yayin-provasi.json, CI 49146898424)
- Karar: yok (yayın anahtarı yalnız `--allow serveslotd`; eklenti imzası ayrı anahtarla — RELEASING.md)
- Açık/sorun: gerçek anahtar ve yayın kullanıcı kararı; rc.7 yalnız prova (taslak yok); push linux koşusunda embedded churn RSS ölçütü bir kez düştü (çeyrek medyanı 5388→5640 KB, sonra düz; yeniden koşuda geçti), macOS koşucu bulunamadı (yeniden koşuda geçti); Windows `bus.rs` çöken eklentiyi Backoff anında yakaladı (restarts 0) — test çökmenin görüldüğünü sayacak şekilde düzeltildi

### faz-10/02-belgeden-kurulum-dumani — tamam (bcaeddad, 098c48a)
- Ne var: install_doc_check.sh README.md'yi de okur, `install-check <tür> systemd` bloklarını yalnız systemd varken koşar (yoksa skip), 3. argümanla JSON yazar; scripts/quickstart_smoke.py (upgrade_check imajlarıyla systemd'li Ubuntu 24.04 / Fedora 42 kabı, tüm bloklar); INSTALL servis bloğu denetimli (`expect=1/1 plugins running`), README Quick start denetimli; CI package-check `kurulum-*.json`, upgrade işi `kurulum-dumani-*.json`
- Sonraki adımın kullanacağı: CI artefaktları `kurulum-<imaj>-<arch>.json`, `kurulum-dumani-{x86,arm64}.json` (kapı 04)
- Çalıştır: `sudo python3 scripts/quickstart_smoke.py --pkg <paket klasörü>`
- Ölçüm: 10/10 kap (5 dağıtım × 2 mimari) 7 blok ok, 0 hata; systemd kaplarında deb 9/9, rpm 8/8, x86 + arm64 (results/2026-12-13-kurulum-dumani.json, CI 49143596931)
- Karar: yok
- Açık/sorun: imza doğrulama bloğu (`verify-sums --trust`) ve kullanıcı birimi (`systemctl --user`) denetimsiz: ilki gerçek yayın anahtarı ister (03 prova), ikincisi oturum açmış kullanıcı ister; yerelde Fedora imajı ağ yüzünden kurulamadı (CI'da geçti)

### faz-10/01-changelog-ve-belge-tutarliligi — tamam (5820057)
- Ne var: CHANGELOG [0.1.0] Faz 5–9 (ödünç API, kayıpsız konular, root'suz kullanıcı oturumu, gözlemlenebilirlik, Security, Versions); VERSIONING protokol 5 (3–5 sunulur), düzen 2; scripts/docs_check.py (results, scripts, examples vb. yolları, `{a,b}` ve `*` desenleri, göreli bağlantılar) check.sh `docs-check` aşamasında; "SDK today" etiketleri düzeltildi
- Sonraki adımın kullanacağı: `python3 scripts/docs_check.py`; README "Quick start" ve docs/INSTALL.md komut blokları (02 duman testi)
- Çalıştır: `python3 scripts/docs_check.py`
- Ölçüm: yok (14 belge, 0 kırık başvuru; sahte başvurular 4/4 yakalandı)
- Karar: yok
- Açık/sorun: VERSIONING protokol 4 diyordu (kod 5) — düzeltildi; belge denetimi kod bloklarındaki yolları da sayar (okurun oluşturacağı yollar `<...>` ile yazılmalı)
