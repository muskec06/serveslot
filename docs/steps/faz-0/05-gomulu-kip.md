# 05 — Gömülü kip: uygulama içinden eklenti sunucusu

**Amaç:** Masaüstü/sunucu uygulamasının kendi eklentilerini ayrı, yalıtılmış süreçte çalıştırması.

**Oku:** 01'in API notları; Edgeslot crates/edgeslot-sdk.

**Yapılacaklar**
- `hostslot` kitaplık crate'i: uygulama süreci içinde gözetmen başlatma, eklentiye kopyasız kanal açma,
  çökme bildirimi ve yeniden başlatma; C ABI (başka dillerden gömmek için) taslağı.
- Örnek uygulama (komut satırı yeterli): akan tampon (ör. ses/görüntü benzeri çerçeveler) eklenti zincirinden
  geçer; bir eklenti kasıtlı çöker, uygulama ayakta kalır ve eklenti geri gelir; kayıp çerçeve sayısı ölçülür.

**Bitti sayılır:** Örnek uygulama ve testi; çökme sonrası uygulama ayakta, ölçüm repoda.

**Kapsam dışı:** GUI çatısı entegrasyonu, macOS/Windows.
