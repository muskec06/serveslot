# 07b — macOS'ta medya hattı, Wasm ve konteyner kıyası

**Amaç:** Faz 0/1'in kalan kıyaslarını Apple Silicon'da yinelemek.

**Önkoşul:** 07a.

**Oku:** docs/BENCHMARKS.md; scripts/bench_wasm.sh; crates/serveslot-bench/src/{pipeline.rs, wasm.rs}.

**Yapılacaklar**
- Medya hattı serveslotd altında vs soket.
- wasmtime/Extism ile aynı filtre (arm64'te native ↔ Wasm farkı Linux x86'dan farklı olabilir; D-027 yöntemi).
- Docker Desktop macOS'ta sanal makine; GitHub macOS koşucusunda iç içe sanallaştırma yoksa "ölçülemedi" ve neden belgelenir.

**Bitti sayılır:** results/<tarih>-arm64-*.json; BENCHMARKS'a makine adıyla eklendi.

**Kapsam dışı:** Windows.
