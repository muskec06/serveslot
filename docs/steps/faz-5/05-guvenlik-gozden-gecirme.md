# 05 — Güvenlik gözden geçirmesi: kum havuzu ve yetkiler

**Amaç:** Bir eklentinin manifestinde olmayan kaynağa erişemediği saldırgan bakışıyla sınanır.

**Önkoşul:** 04.

**Oku:** crates/serveslot-core/src/platform/linux*, docs/MANIFEST.md, SECURITY.md (yoksa yazılır).

**Yapılacaklar**
- Kötü niyetli eklenti test takımı: dosya sistemi dışı okuma/yazma, ağ, ptrace, başka eklentinin belleği/soketi, /proc sızıntıları, setuid, kaynak tüketimi (fork bombası, bellek).
- Bulunan açıklar düzeltilir; SECURITY.md (bildirim yolu, kapsam).

**Bitti sayılır:** takım CI'da yeşil; her girişim reddediliyor ya da belgelenmiş sınır.

**Kapsam dışı:** Çekirdek (kernel) açıkları; dış denetim firması (kullanıcı kararı).
