# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-10/03 İmzalı yayın provası ve yayın kılavuzu.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| [03-imzali-yayin-provasi](steps/faz-10/03-imzali-yayin-provasi.md) | bekliyor | |
| [04-faz10-kapisi](steps/faz-10/04-faz10-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)
- Kayıplı girişte aktarıcının kareyi yerinde okuması: yavaş okuyucuda (TSan) karelerin çoğu yırtık atılır; `recv_with` önce denetimli kopya alır (92bcc5f)
- Intel'de 1 MB yerinde okumayı hızlandırmak için `commit`te `cldemote` (yayıncı CPU ~3×) ve `borrow`da kaydın tamamına `prefetcht1` (kazanç yok, 2 MB'ta kötü) alınmadı (results/2026-12-12-x86-xeon-yerel-1mb-vektor.json)

## Devir notları (son 3)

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

### faz-9/07-faz9-kapisi — tamam, kapı 4/5 (1b80219)
- Ne var: scripts/gate_faz9.py (5 ölçüt, Faz 8 kapısını çağırır), collect_evidence.py iptal koşuları atlar; bench `rust-loan-call`; demo relay `recv_with` (kayıpsızda yerinde, kayıplıda denetimli kopya); demo soak öldürmeyi bir kez yeniler; sanitize.sh `SERVESLOT_SANITIZER` (demo testi 250 kare/sn)
- Sonraki adımın kullanacağı: `python3 scripts/collect_evidence.py --sha <commit> --dir <d>` → `gate_faz9.py --evidence <d>`
- Çalıştır: `python3 scripts/gate_faz9.py --evidence <klasör> --out results/<tarih>-gate-faz9.json`
- Ölçüm (19c549b, CI): ödünç/soket 1 MB Rust 6,39× / 4,41×, C 5,27× / 3,28× (EPYC 7763 / arm64); 2 sa soak RSS 5156→5172 KB x86, 4468→4490 arm64; fuzz 5×30 dk bulgu yok; embedded soak 479 öldürme, 0 kaçırma (results/2026-12-13-gate-faz9.json, -kapi9-*.json)
- Karar: D-110, D-111
- Açık/sorun: ölçüt 2'de EPYC 7763 4 MB C CPU 0,605 > 0,6 (D-112 ile kabul; kapı yeniden: PASSED); C 4 MB/soket bu koşuda 2,71×; Python ≥3× açık (D-109)

