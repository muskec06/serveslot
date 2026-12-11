# 06b — Bağımsız güvenlik kod incelemesi

**Amaç:** Çekirdek, sonuçlar verilmeden bağımsız bir gözle incelenir.

**Önkoşul:** 06a.

**Oku:** docs/THREAT_MODEL.md; incelenecek kod: crates/serveslot-core/src/{control,bus,supervisor,install,package,sign}.rs, crates/serveslot-sdk/src/{ring,map}.rs, crates/serveslotd/src/{status,handoff}.rs, platform/*/sandbox.rs.

**Yapılacaklar**
- Ayrı alt-ajanlarla (kod verilerek, önceki bulgular verilmeden) güvenlik incelemesi; her bulgu doğrulanır, düzeltilir veya gerekçeyle kapatılır.
- Özet results/'ta.

**Bitti sayılır:** İnceleme bulguları kapandı (düzeltildi veya SECURITY.md'de gerekçeli).

**Kapsam dışı:** Ücretli dış denetim (kullanıcı kararı).
