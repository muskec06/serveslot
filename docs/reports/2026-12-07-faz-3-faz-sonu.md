# Serveslot ilerleme raporu — 2026-12-07 — faz-3 faz sonu

## Özet
**Güncelleme (08a):** Kapı geçti (D-049). 64 KiB düşüşünün nedeni çekirdek uyandırmasıydı; Windows'ta engellemeden önce 1000 yoklama (D-048) ile EPYC 9V74'te en iyi halka 17,7–38,1 GB/s / AF_UNIX 6,3–11,5 (16/16 tur); Windows kapısı 9/9 (run 47808864554). Aşağısı ilk kapı koşularının kaydıdır.

Windows'ta ürün tamam: servis, imzalı paket ve geri alma, kendini güncelleme, AppContainer + Job sınırları, kaldırmada iz bırakmayan temizlik. Faz 3 kapısının iki koşusunun ikisinde de 9 ölçütün 8'i her seferinde geçti. Ölçüt 7 (64 KiB'de en iyi SDK yolu tüm rakiplerden hızlı ve CPU'da ucuz) bir makinede geçti, diğerinde geçmedi. Linux (gate_faz1) ve macOS (gate_faz2) kapıları yeniden koşuldu, ikisi de geçti.

## Kapı koşuları (Windows Server 2025, 4 vCPU, GitHub Actions)
| Koşu | Makine | Sonuç | Kaynak |
| --- | --- | --- | --- |
| 47778147706 | Xeon Platinum 8573C | 8/9 (yalnız belge bloğu: yanlış komut, düzeltildi) | results/2026-12-07-x86-gate-faz3-a.json |
| 47787542016 | EPYC 9V74 | 8/9 (ölçüt 7: 64 KiB) | results/2026-12-07-x86-gate-faz3-b.json |
| Linux gate_faz1 | Xeon 4 vCPU VM | 9/9 | results/2026-12-07-x86-gate-faz1-tekrar.json |
| macOS gate_faz2 | Apple M (macos-15) | 9/9 (ilk koşu 8/9: medya p50 %1 geride) | results/2026-12-07-arm64-gate-faz2-tekrar.json |

## Ölçümler (4 MiB tampon, D-031)
| Metrik | Koşu a (Xeon) | Koşu b (EPYC 9V74) | Hedef |
| --- | --- | --- | --- |
| 64 KiB: en iyi halka / AF_UNIX MB/s | 17377 / 7181 (2,4×) | 6268 / 10427 (0,6×) | > rakip |
| 1 MiB: kayıpsız konu / AF_UNIX MB/s | geçti | 40592 / 7949 (5,1×) | > rakip |
| 4 MiB: kayıpsız konu / AF_UNIX MB/s | geçti | 21741 / 9725 (2,2×) | > rakip |
| Medya 30 fps p50: kayıpsız / AF_UNIX | geçti | 2,21 / 3,86 ms | < rakip |
| Native / wasmtime (aynı filtre) | geçti | 2,2–2,4× hızlı | hızlı |

## Bulgu: 64 KiB'de makineye bağlı düşüş
Koşu b'de bizim 64 KiB yolumuz diğer makinelerin üçte birine düştü: koşu a'da 17377 MB/s, 07a'da (EPYC 7763) 16778 MB/s. AF_UNIX ise normaldi. Neden henüz bilinmiyor; aday 2 ms bekleme dilimi ile uyandırma etkileşimi (D-036). 1 MiB ve üstünde üstünlük her üç makinede de korunuyor (2,2–5,6×).

## Bu fazın kararları
- D-033–D-045 (Windows ortamı, handle geçişi, olaylı uyandırma, AppContainer, servis, paket, güncelleme, kıyas yöntemi, kaldırma).

## Riskler ve açık konular
- 64 KiB'de Windows'ta üstünlük tutarlı değil → incelenmeli (bir adım).
- Docker ile Windows'ta Linux konteyneri kıyası yapılamadı (koşucuda yok).
- Dağıtımda K=2 düşüşü açıklanmadı.
- Tüm sayılar bulut VM'lerinden; çıplak donanım ölçülmedi.

## Sıradaki
- Kullanıcı kararı verildi: önce 64 KiB (08a, tamam). Sonraki faz PROJECT.md'de tanımlı değil: kullanıcıya sorulur.
- Lisans/ürün: AGPL-3.0-only sürüyor (D-026); yayın kapsam dışı.
