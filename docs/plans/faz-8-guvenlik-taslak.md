# Faz 8 (taslak) — Güvenlik denetimi ve sertleştirme

Kullanıcı isteği (2026-12-09): güvenlik kontrolleri plana eklensin. Faz 7 kapısında
(faz-7/04) "devam" seçeneği olarak önerilir; adım dosyaları kapı adımında
docs/steps/faz-8/ altına bu taslaktan yazılır (D-080).

## Şimdiye kadar yapılanlar (Faz 0–7)
- Linux yalıtımı: nobody + no_new_privs, Landlock, seccomp, ağ ad alanı, özel /dev, cgroup sınırları (SECURITY.md).
- Saldırgan eklenti takımı (scripts/hostile_check.py): root ile 60/60, root'suz 61/61, yalnız Linux (D-063, D-074).
- Fuzz: manifest, mesaj, paket, imza ayrıştırıcıları (fuzz/, fuzz.yml), bulgu yok (D-061, D-063).
- İmzalı paketler, kötü sürümde otomatik geri alma; lisans denetimi CI'da (D-052).
- macOS Seatbelt ve Windows AppContainer testleri çekirdek test takımında var, saldırgan takımı yok.

## Açıklar (bu fazın konusu)
| # | Adım | Ne | Bitti sayılır |
| --- | --- | --- | --- |
| 01 | Tehdit modeli | docs/THREAT_MODEL.md: varlıklar, saldırganlar (kötü eklenti, kötü paket, yerel kullanıcı, kötü uygulama), güven sınırları, kapsam dışı | Her sınır için en az bir test/ölçüt adı |
| 02 | Bağımlılık açıkları | cargo-deny advisories (RUSTSEC) CI'da, her push ve haftalık; bulguda CI kırmızı | CI adımı yeşil, istisnalar gerekçeli |
| 03 | Paylaşımlı bellek protokolü saldırıları | Kötü abone/yayıncı: imleç/başlık/sıra sayacına çöp yazma, lossless konuda imleci dondurma (yayıncıyı kilitleme), kayıt boyu taşması; çalışma zamanı ve SDK'lar çökmez, takılan okuyucu bırakılır veya yayıncı zaman aşımıyla döner | hostile_check'e yeni saldırılar yeşil; ring başlığı fuzz hedefi |
| 04 | unsafe denetimi | 339 `unsafe` geçişinin listesi, SAFETY gerekçesi; ring/mmap kodu Miri veya ASan/TSan altında | Gerekçesiz unsafe yok; sanitizer koşusu temiz |
| 05 | macOS/Windows saldırgan takımı | hostile_check'in Seatbelt ve AppContainer portu (dosya, ağ, süreç, bellek, sinyal saldırıları) | İki platformda tüm saldırılar reddedilir |
| 06 | Paket/güncelleme saldırıları ve kod incelemesi | Sürüm düşürme, eski imza tekrarı, yol geçişi (../), sembolik bağ, sıkıştırma bombası; denetim soketi yetkisi; bağımsız güvenlik incelemesi | Her saldırının testi; inceleme bulguları kapandı |
| 07 | Kapı | scripts/gate_faz8.py: 02–06 uçtan uca | Kapı geçti, rapor |

## Kullanıcı kararı gerekebilecekler
- Dış (ücretli) güvenlik denetimi veya bug bounty: maliyet kararı, kullanıcıya sorulur.
- GitHub özel açık bildirimi (private vulnerability reporting) açma: daha önce reddedildi, kullanıcı ayarı.
