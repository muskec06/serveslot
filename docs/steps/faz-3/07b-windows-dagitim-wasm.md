# 07b — Windows'ta dağıtım ve Wasm kıyası

**Amaç:** Bir üretici çok tüketici (dağıtım) ve native vs wasmtime/Extism kıyası Windows'ta.

**Önkoşul:** 07a.

**Oku:** docs/BENCHMARKS.md (macOS bölümü); crates/serveslot-bench/src/{fanout,wasm}.rs.

**Yapılacaklar**
- `fanout` Windows'ta: AF_UNIX, TCP üzerinden gRPC, olaylı halka; ayrıca SDK kayıpsız konusu K imleçle (`ring-lossless`, tüm platformlarda; abonelerin katılmasını `joins` ile bekler).
- `wasm` Windows'ta (wasmtime/extism Windows bağımlılığı); D-027: 5 dönüşümlü tur.
- Rakip tamponları varsayılan ve 4 MiB (D-031), aynı CI işi.

**Bitti sayılır:** results/<tarih>-x86-win-{dagitim,wasm}*.json; BENCHMARKS Windows bölümüne eklenir.

**Kapsam dışı:** medya hattı, ACL temizliği, boşta uyandırma CPU'su (07c).
