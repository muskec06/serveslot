# 01 — Tehdit modeli

**Amaç:** Neyi kime karşı koruduğumuzu tek belgede yazmak; sonraki adımların testleri buna bağlanır.

**Önkoşul:** Faz 7 kapısı.

**Oku:** SECURITY.md, docs/plans/faz-8-guvenlik-taslak.md, scripts/hostile_check.py (başlık), docs/PROTOCOL.md (grep: ring, signal).

**Yapılacaklar**
- docs/THREAT_MODEL.md (İngilizce): varlıklar (host süreci, diğer eklentiler, kullanıcı dosyaları, paket deposu, imza anahtarı), saldırganlar (kötü eklenti, kötü paket, yerel kullanıcı, kötü gömülü uygulama), güven sınırları (kontrol kanalı, paylaşımlı bellek, paket kurulumu, slots klasörü), platform farkları (Linux / macOS / Windows), kapsam dışı.
- Her sınır için mevcut test/ölçüt adı veya "eksik → faz-8/NN".
- SECURITY.md'ye bağlantı.

**Bitti sayılır:** THREAT_MODEL.md repoda; her sınırın en az bir test adı veya planlı adımı var.

**Kapsam dışı:** Yeni test yazmak (03–06).
