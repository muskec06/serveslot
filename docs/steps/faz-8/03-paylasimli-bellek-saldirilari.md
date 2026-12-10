# 03 — Paylaşımlı bellek protokolü saldırıları

**Amaç:** Kötü bir eklenti halka ve sinyal sayfası üzerinden çalışma zamanını, gömülü uygulamayı veya diğer eklentileri çökertemez ya da süresiz kilitleyemez.

**Önkoşul:** 01.

**Oku:** crates/serveslot-sdk/src/ring.rs, crates/serveslot-core/src/bus.rs, scripts/hostile_check.py, THREAT_MODEL.md.

**Yapılacaklar**
- Saldırılar (hostile_check'e): halka başlığına / `write_seq`'e çöp yazma, kayıt uzunluğu taşması, imleç yuvasına çöp, lossless konuda imleci dondurma (yayıncıyı kilitleme), başkasının imlecini oynatma, katılma sayacını şişirme.
- Beklenen: okuyucular sınır dışına okumaz, çökmez; lossless yayıncı zaman aşımıyla döner veya takılan okuyucu bırakılır; çalışma zamanı ayakta.
- Halka başlığı için fuzz hedefi (okuyucu tarafı).
- Bulunan açık düzeltilir; tasarım kararı DECISIONS'a.

**Bitti sayılır:** Yeni saldırılar iki mimaride yeşil; fuzz hedefi 30 dk bulgusuz.

**Kapsam dışı:** macOS/Windows portu (05).
