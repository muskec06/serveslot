# 07b — Windows'ta dağıtım, medya, Wasm; ACL temizliği

**Amaç:** Faz 0/2 kıyaslarının kalanı Windows'ta: bir üretici çok tüketici (dağıtım), medya hattı, native vs wasmtime/Extism. Docker: Windows koşucusunda Linux konteyneri yoksa "ölçülemedi". Kaldırılan eklentinin AppContainer profili ve ACL girdileri temizlenir.

**Önkoşul:** 07a.

**Oku:** docs/BENCHMARKS.md (macOS bölümü); crates/serveslot-bench/src/{fanout,pipeline,wasm}.rs.

**Yapılacaklar**
- `fanout`, `pipeline`, `plugin-*`, `wasm` komutları Windows'ta (07a'nın Setup/Listener düzeni; wasmtime/extism Windows bağımlılığı).
- Medya hattı eklentileri serveslotd altında Windows'ta (tests/media_plugins.rs).
- Kaldırılan eklentinin AppContainer profili (`DeleteAppContainerProfile`) ve yol ACE'leri silinir; testi vardır.
- Uyandırmanın boşta CPU'su ölçülür (03'ten açık).

**Bitti sayılır:** results/<tarih>-x86-win-{fanout,media,wasm}.json; BENCHMARKS Windows bölümü tamamlanır.

**Kapsam dışı:** —
