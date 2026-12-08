# 04b — Masaüstü zinciri: kopyasız yol kıyası ve demo

**Amaç:** Kopyasız yolun masaüstü kazancı ölçülür: 04a'daki filtre zinciri, aynı iş ve aynı makinede Unix soket üzerinden kurulan eşiyle kıyaslanır.

**Önkoşul:** 04a.

**Oku:** examples/desktop, docs/PROJECT.md "Rakipler ve konum", Faz 0 kıyas düzeneği (crates/serveslot-bench).

**Yapılacaklar**
- Aynı zincir (C → Python → Rust, aynı kare boyutu ve hızı) Unix soket üzerinden; kare gecikmesi (p50/p99), CPU ve ulaşılan kare hızı iki yolda ölçülür.
- results/ altında iki mimaride; ayar farkları belgelenir.
- README'de kısa demo bölümü (yalnız ölçülmüş sayılarla).

**Bitti sayılır:** ölçüm results/'ta, README demo bölümü.

**Kapsam dışı:** uygulama mağazası dağıtımı.
