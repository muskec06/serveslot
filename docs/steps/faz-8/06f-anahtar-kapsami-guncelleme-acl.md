# 06f — Anahtar kapsamı, çalışma zamanı denemesi, Windows ACL (P4, P5, X6)

**Amaç:** 06b'nin kalan kurulum/güncelleme bulguları kapanır.

**Önkoşul:** 06e.

**Oku:** crates/serveslot-core/src/{sign,selfupdate}.rs, crates/serveslot-core/src/platform/windows/sandbox.rs, crates/serveslot-core/src/supervisor.rs (`sandbox_rules`).

**Yapılacaklar**
- P4: güvenilen anahtar `.pub` dosyasında `allow` satırıyla kapsamlanır; çalışma zamanı ve sürüm özetleri tam `serveslotd` girdisi ister (D-099); `keygen --allow`.
- P5: daemon kapalıyken kurulan çalışma zamanı sürümü (`good` değil, `previous` var) ilk başlangıçta denemeye girer; deneme bitince `good` yazılır.
- X6: Windows'ta SID'e verilen yollar iş klasörünün yanında `sandbox-grants`'e yazılır; düşen ya da azalan yol başlangıçta geri alınır, kaldırmada kayıtlıların hepsi.

**Bitti sayılır:** Her bulgu testli düzeltildi; SECURITY.md, PACKAGE.md, THREAT_MODEL (B1, B7, B8) güncel.

**Kapsam dışı:** Ücretli dış denetim, yayın anahtarı (kullanıcı kararı).
