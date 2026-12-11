# 06c — Paylaşımlı bellek: inceleme bulgularının düzeltilmesi

**Amaç:** 06b incelemesinin paylaşımlı bellek bulguları (results/2026-12-11-guvenlik-incelemesi.json: S1–S6, K2) kapanır.

**Önkoşul:** 06b.

**Oku:** crates/serveslot-sdk/src/{ring,map}.rs, sdk/c/serveslot_plugin.h, sdk/python/serveslot_plugin.py, supervisor.rs (`restart_stalled_readers`).

**Yapılacaklar**
- S1: yayıncı sınırı `min(seq, en küçük imleç) + kapasite`; `joins` yalnız iyileştirme (Rust, C, Python); yırtık ödünç okuma hata döner. Saldırı testine `forge-joins` kipi.
- S2: ödünç okumada belge/tasarım (kopyala ya da atomik görünüm). S3: erken dönen beklemeler sayılır, art arda N'de en az SLICE_MIN uyunur. S5: Python bariyer ya da belgelenmiş x86 sınırı. S6: C'de 64 bit stride, fstat denetimi.
- K2/S4: takılma öldürmeleri ayrı sayılır, kararlı çalışmayla sıfırlanmaz; sınırda eklenti `failed`.

**Bitti sayılır:** Her bulgu düzeltildi ya da SECURITY.md'de gerekçeli; saldırı testi yeşil.

**Kapsam dışı:** Sandbox (06d), kurulum (06e).
