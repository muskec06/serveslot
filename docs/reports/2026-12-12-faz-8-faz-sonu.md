# Serveslot ilerleme raporu — 2026-12-12 — faz-8 faz sonu

## Özet
Faz 8 kapısı geçti (6/6). Kanıtın hepsi tek commit'ten (77f04e4) geliyor ve Faz 7, 6, 5 ve 4 kapıları da aynı kanıtla geçti.
Bağımsız incelemenin 29 bulgusunun 29'u ya düzeltildi ya da gerekçesiyle belgelendi. Paylaşımlı bellek saldırılarının 10'u da dört platformda beklentiyi karşıladı.
Bu dönemin en önemli kazanımı: eklenti artık öldürülmekten kaçamıyor ve bozuk bir slot daemon'u durduramıyor. Ayrıca bir eklenti satıcısının imza anahtarı çalışma zamanını değiştiremiyor.

## Tamamlanan adımlar (bu rapor dönemi)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 06f anahtar kapsamı / güncelleme / ACL | 37c0337 | Anahtarda `allow` kapsamı; kapalıyken kurulan çalışma zamanı denemede; Windows izin defteri |
| 07 Faz 8 kapısı | 77f04e4 | gate_faz8.py + collect_evidence.py; saldırı çıktısı dört platformda CI artefaktı |

## Ölçümler
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | 154 geçti, `check.sh` yeşil; linux/macos/windows/audit/fuzz/sanitize/release CI yeşil | 130 (Faz 7 sonu) | yeşil |
| Paylaşımlı bellek saldırıları | 10/10 beklenen; x86 ve arm64 Linux, macOS arm64, Windows x86 | yalnız x86 (03a) | hepsi |
| hostile_check kök / kullanıcı | 70/70 ve 70/70 (x86 ve arm64) | 61/61 (Faz 7) | hepsi |
| İnceleme bulguları | 29/29 düzeltildi veya belgelendi | 26/29 | 29/29 |
| RUSTSEC / unsafe / sanitizer | 283 crate temiz, yok sayılan 0; 272 unsafe, gerekçesiz 0; ASan ve TSan temiz | aynı | temiz |
| Lossless / soket verimi, aşırı yük | 1,03× x86 (Xeon 6975P), 1,05× arm64 | 1,03× / 1,68× | ≥0,95×, kayıp 0 |
| 2 saatlik soak, RSS (ilk/son üçte bir medyanı) | 5100→5128 KB x86, 4508→4538 KB arm64 | 2 sa geçti | sızıntı yok |
| Fuzz (5 hedef × 30 dk) | bulgu yok (ring 9,6 M, message 669 M koşu) | 4 hedef | bulgu yok |

Makineler: GitHub koşucuları (x86 Xeon 6975P-C, arm64 ubuntu-24.04-arm, macos-15 M1 sanal, Windows Server 2025). Kaynak: results/2026-12-12-gate-faz8.json, results/2026-12-12-kapi8-*.json (linux 48986890976, fuzz 48986893051, sanitize 48986895014, rc.5 taslağı 48986897468).

## Yeni kararlar
- D-098: Kurulumda küme doğrulaması, slot kilidi, güvenli geçici dosya ve durum istemcisi bütçesi.
- D-099: Anahtar kapsamı; çalışma zamanı paketi için tam `serveslotd` girdisi şart.
- D-100: Faz 8 kapısı geçti.

## Riskler ve açık konular
- Belgeli sınırlar: aynı uid'li bir eklenti salt okunur halkayı yazılabilir açabilir (etkisi B5 ile sınırlı). Landlock ABI < 6'da aynı uid'li süreçlere sinyal gönderilebilir. Gizli dizinler dışındaki Unix soketlerine yol ile erişilebilir. Ücretli dış denetim yapılmadı (kullanıcı kararı).
- `allow` satırı olmayan eski anahtarlar artık çalışma zamanını imzalayamıyor. Yayın anahtarı `--allow serveslotd` ile üretilmeli; yayın kararı kullanıcıda.
- Windows'ta `registered_word_wakes_through_its_event` testi zamanlamaya bağlı olarak bir kez kırıldı ve yeniden koşuda geçti. Test bu adımda deterministik yapıldı.

## Sıradaki
- Faz 9 kullanıcı kararı. Öneri: kopyasız SDK API'si (slot içinde okuma/yazma; EPYC 7763'teki verim açığı). Alternatifler: v0.1.0 yayın hazırlığı veya macOS/Windows paketleri.
- Kullanıcıdan beklenen: devam / yön değiştir / dur.
