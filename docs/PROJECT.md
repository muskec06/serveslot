# Serveslot — proje tanımı

Edgeslot'un küçük kart için kurduğu modelin (eklenti = ayrı süreç, native hız, yetki = fd,
kopyasız paylaşımlı bellek, imzalı paket + geri alma) sunucu ve masaüstüne taşınması. Ayrı repo
(bu repo); lisans ücretli katman kararıyla verilir (D-001). Edgeslot küçük kart ürünü olarak kalır
(muskec06/edgeslot, Apache-2.0; bölünme kararı orada D-063/D-064).

## Ad
`serveslot` (2026-12-04, D-014; önceki çalışma adı Hostslot, D-009): eklentilere hizmet eden sunucu,
Edgeslot ile aile adı. crates.io, PyPI, npm ve GitHub'da (repo/kullanıcı) boş; serveslot.com'un DNS kaydı yok.
Marka tescili araştırması kullanıcıda.

## Rakipler ve konum
| Rakip | Güçlü yanı | Serveslot'un farkı | Serveslot'un zayıflığı |
| --- | --- | --- | --- |
| systemd (servis yalıtımı) | Her Linux'ta var, ek yük yok | Eklentiler arası kopyasız veri yolu, fd ile aygıt/peer yetkisi, imzalı paket + otomatik geri alma | systemd'nin yaygınlığı; yalnızca Linux |
| Docker / Podman | İmaj ekosistemi, ağ, araçlar | Açılış ve bellek (ölçüldü: ilk kayıt 13 vs 740 ms, RSS 2,5 vs 190 MB, x86), tek ikili | Ekosistem yok; kök dosya sistemi kipi yok (Edgeslot D-060) |
| WASM (wasmtime, Wasmer, Extism) | Güçlü sandbox, taşınabilir, çok platform | Native hız, her dil/ikili, iş parçacığı/SIMD/GPU kısıtı yok | Yalıtım çekirdek paylaşımlı (seccomp/Landlock), WASM'den zayıf |
| Süreç dışı eklenti kitaplıkları (hashicorp go-plugin, gRPC/stdio) | Basit, olgun | Veri kopyalanmaz (memfd halka); çökme izolasyonu + yeniden başlatma hazır | Büyük ikili protokol değişikliği |
| Flatpak / uygulama sandbox'ı | Masaüstü uygulama yalıtımı | Uygulama değil eklenti düzeyi; uygulamaya gömülebilir | Masaüstü dağıtım kanalı yok |
| Firecracker / microVM | En güçlü yalıtım | ms düzeyi açılış, MB altı ek yük | Çok kiracılı güvenilmez kod için yetersiz yalıtım |

**Konum:** "Native hızda, kopyasız veri akışlı, çökme izole eklenti sunucusu." Hedef iş yükleri:
medya/ses/video ve veri hatları (çerçeve/tampon kopyası maliyetli), endüstriyel PC/SCADA, üçüncü
taraf native eklenti alan masaüstü uygulamaları (ses, CAD, IDE). Güvenilmez çok kiracılı kod hedef değil.

## Performans iddiaları (ölçülen / ölçülecek)
- Ölçüldü (Edgeslot, x86; results Edgeslot reposunda): veri yolu p50/p99 36/121 µs (küçük kayıt); Docker'a göre bellek ~75×, açılış ~58× az.
- Ölçüldü (faz-9/06b, GitHub runner EPYC 7763 ve arm64, 4 vCPU, 3 tekrar medyanı;
  results/2026-12-13-{x86-epyc7763,arm64}-buyuk-kiyas.json): 1–4 MB kayıtta Rust ve C ödünç yolu Unix
  soketin 3,1–5,7×'i verim, kayıt başına 3,1–6,2× az CPU; gRPC'nin 7,9–22×'i; Extism çağrısının 8–18×'i.
  Python, her bayta CRC-32 uygulayan tüketiciyle soketin 1,3–1,5×'i (CPU 0,60–0,67×; darboğaz CRC).
  Docker'a göre 1 MB/ms zincirde açılış 15–20 / 170–212 ms, RSS 22–23 / 159 MB, gecikme yakın.
  Ayrıntı docs/BENCHMARKS.md.
- Hedef (doğrulanmadan yazılmaz): büyük çerçevede kopyalı IPC'ye göre belirgin düşük CPU ve gecikme.

## Riskler
- Sunucuda bellek avantajı değersiz; fark kopyasız veri ve işletim kolaylığında kanıtlanmalı.
- macOS/Windows: sandbox, paylaşımlı bellek ve tanımlayıcı geçişi baştan yazılır (en büyük maliyet).
- Yalıtım iddiası "dar yetki + çökme izolasyonu" ile sınırlı tutulur (PROJECT §9).

## 12 aylık yol haritası
| Dönem | Edgeslot (küçük kart) | Serveslot |
| --- | --- | --- |
| 1–3. ay | Bakım; ortak çekirdek ayrı crate'ler (supervisor, veri yolu, paket); yayın yok (Edgeslot D-062) | Repo iskeleti; kıyas ölçümü (yukarıdaki liste); Linux sunucu: systemd entegrasyonu, çoklu eklenti, yük testi |
| 4–6. ay | Kart gelirse [KART] ölçümü | Linux masaüstü: gömülebilir eklenti sunucusu kitaplığı + örnek uygulama; C/Python/Rust SDK ortak |
| 7–9. ay | Filo yönetimi ertelendi (Edgeslot D-064) | macOS: sandbox + paylaşımlı bellek + tanımlayıcı geçişi |
| 10–12. ay | — | Windows; lisans ve ürün/gelir kararı (Edgeslot D-006 yeniden ele alınır) |

## Fazlar
| Faz | Ad | Kapı (ölçülebilir) |
| --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | Büyük kayıtta kopyasız yol Unix soket ve gRPC'den hızlı ve az CPU'lu (ölçülü); sunucu kipi systemd altında 100 eklentiyle; gömülü kipte eklenti çökünce uygulama ayakta |
| 1 | Linux sunucu ve masaüstü ürünü | SDK'lar, paket/geri alma, belgeler; gerçek iş yükü örneği (medya veya veri hattı) |
| 2 | macOS | Aynı kapı denetimleri macOS'ta |
| 3 | Windows | Aynı kapı denetimleri Windows'ta; lisans/ürün kararı |
| 4 | Yayın hazırlığı | Üç platformda imzalı paketler temiz makinede kurulur, örnek eklentiler çalışır, kaldırma iz bırakmaz; lisans denetimi temiz; taslak Release CI'da (yayın kullanıcı onayıyla) |
| 5 | Linux üretim sağlamlığı | İki sürüm arası yükseltme/geri sürüm; 2 saatlik dayanıklılıkta sızıntı yok; durum/metrikler; ayrıştırıcılar fuzz bulgusuz; kötü niyetli eklenti takımı yeşil |
Faz 1–3 adım dosyaları, önceki fazın kapı adımında ölçüm sonuçlarına göre yazılır.

## Kapı ayrıntısı (Faz 0)
Linux x86_64'te: kıyas ölçümü results/'ta; büyük kayıtta kopyasız yolun Unix soketten ve gRPC'den
hızlı olduğu ölçülü (değilse yön değiştirilir); bir masaüstü örnek uygulamada eklenti çökünce uygulama ayakta.
