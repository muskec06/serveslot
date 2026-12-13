# 06a — Masaüstü zinciri kopyasız yolda

**Amaç:** Masaüstü/medya zinciri ödünç API'sini kullanır; kayıpsız zincir aynı düzenekte sokete karşı yeniden ölçülür (06'nın ilk yarısı).

**Önkoşul:** 03, 04, 05.

**Oku:** scripts/desktop_bench.py, examples/desktop/{chain.py,invert.c,posterize.py}, docs/reports/2026-12-10-faz-7-faz-sonu.md (EPYC 7763 açığı).

**Yapılacaklar**
- C → Python → Rust zinciri ödünç yoluna geçer (invert.c `ssp_recv_begin`/`ssp_send_begin`, posterize.py `borrow`/`loan`, relay 05'te); sürücü kareyi yuvaya yazar, dönen karenin yalnız başlığını yerinde okur; soket zinciri değişmez.
- Kayıpsız kipte aşırı yükte verim ve kare başı CPU, CI x86 ve arm64'te.

**Bitti sayılır:** results/<tarih>-*-kopyasiz-zincir.json; EPYC 7763'te (veya o koşudaki x86'da) lossless zincir ≥0,95× soket ya da gerekçeli açık; gate_faz7 ölçütü bozulmaz.

**Kapsam dışı:** Rakip kıyası (06b).
