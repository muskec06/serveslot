# 08a — Windows'ta 64 KiB düşüşü

**Amaç:** Faz 3 kapısı ölçüt 7'nin EPYC 9V74'te geçmemesinin nedeni bulunur ve giderilir; kapı yeniden koşulur (D-046).

**Önkoşul:** 08 (kapı betiği hazır).

**Oku:** results/2026-12-07-x86-gate-faz3-{a,b}.json; crates/serveslot-proto/src/platform/windows.rs (`wait`, 2 ms dilim, D-036); crates/serveslot-bench/src/paths.rs (halka yolları).

**Yapılacaklar**
- 64 KiB'de halka, 1 kopyalı halka ve kayıpsız konu tekrarlanır (aynı işte, birkaç tekrar); koşu b'de 6268 MB/s, koşu a'da 17377 MB/s.
- Bekleme/uyandırma sayaçları (uyku sayısı, dilim süresi) ile darboğaz bulunur; aday: 2 ms dilim, olay sıfırlama yarışı, çekirdek yerleşimi.
- Düzeltme; Linux/macOS kıyası bozulmaz.
- Windows kapısı (gate=true) yeniden: 9/9 geçerse faz kapanışı ve faz raporu güncellenir.

**Bitti sayılır:** kapı 9/9 (aynı CPU ailesinde en az bir koşu dahil) ya da nedeni ölçümle belgelenmiş ve kullanıcıya yeniden sorulmuş.

**Kapsam dışı:** Yayın; lisans metinleri (D-047, hukuki hazırlık kullanıcıda).
