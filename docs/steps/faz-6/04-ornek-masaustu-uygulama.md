# 04 — Örnek masaüstü uygulaması

**Amaç:** Gerçek bir masaüstü uygulaması eklentileri gömülü kipte kullanır; eklenti çökünce pencere açık kalır, kullanıcı bildirim görür, eklenti yeniden başlar.

**Önkoşul:** 03.

**Oku:** docs/EMBEDDING.md, docs/PROJECT.md "Rakipler ve konum".

**Yapılacaklar**
- examples/desktop: görüntü/ses filtresi zinciri (eklentiler C, Python, Rust); arayüz araç takımı adımda seçilir (bağımlılık yalnız örnekte, çekirdeğe girmez), karar DECISIONS'a.
- Başsız (Xvfb) uçtan uca test: kare akışı, eklenti çökertme, pencere ayakta, kare kaybı sayılır.
- Kopyasız yolun masaüstü kazancı ölçülür (aynı zincir soket üzerinden kıyas).

**Bitti sayılır:** CI'da başsız test yeşil; ölçüm results/'ta; README'de kısa demo bölümü.

**Kapsam dışı:** Uygulama mağazası dağıtımı.
