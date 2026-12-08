# 04a — Örnek masaüstü uygulaması

**Amaç:** Gerçek bir masaüstü uygulaması eklentileri gömülü kipte kullanır; eklenti çökünce pencere açık kalır, kullanıcı bildirim görür, eklenti yeniden başlar.

**Önkoşul:** 03b.

**Oku:** docs/EMBEDDING.md, docs/PROJECT.md "Rakipler ve konum".

**Yapılacaklar**
- examples/desktop: görüntü filtresi zinciri (eklentiler C, Python, Rust); arayüz araç takımı seçilir (bağımlılık yalnız örnekte, çekirdeğe girmez), karar DECISIONS'a.
- Başsız (Xvfb) uçtan uca test: kare akışı, eklenti çökertme, pencere ayakta, bildirim, kare kaybı sayılır; CI'da iki mimaride.

**Bitti sayılır:** CI'da başsız test yeşil; sonuç results/'ta.

**Kapsam dışı:** soket kıyası ve README demo bölümü (04b); uygulama mağazası dağıtımı.
