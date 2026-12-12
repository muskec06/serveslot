# 06 — Zincirlerde kopyasız yol ve rakip kıyası

**Amaç:** Masaüstü/medya zinciri ödünç API'sini kullanır; kopyasız üstünlük aynı düzenekte yeniden ölçülür.

**Önkoşul:** 03, 04, 05.

**Oku:** scripts/desktop_bench.py, crates/serveslot-bench (kıyas), docs/reports/2026-12-10-faz-7-faz-sonu.md (EPYC 7763 açığı).

**Yapılacaklar**
- C → Python → Rust zinciri ödünç yoluna geçer; kayıpsız kipte aşırı yükte verim ve kare başı CPU.
- Büyük kayıt kıyası (64 KB–4 MB) Unix soket, gRPC/go-plugin, Extism, Docker ile aynı makine ve yükte tekrarlanır.
- README ve PROJECT yalnız ölçülen sayılarla güncellenir.

**Bitti sayılır:** results/<tarih>-*-kopyasiz-zincir.json ve -kiyas.json; EPYC 7763'te lossless ≥0,95× soket ya da gerekçeli açık.

**Kapsam dışı:** Yeni rakip.
