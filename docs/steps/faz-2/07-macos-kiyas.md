# 07 — macOS'ta rakip kıyası

**Amaç:** Faz 0/1 kıyaslarını Apple Silicon'da yinelemek; iddia ölçümle.

**Önkoşul:** 06.

**Oku:** docs/BENCHMARKS.md; scripts/bench_ipc.sh, bench_rakip.sh, bench_wasm.sh.

**Yapılacaklar**
- Halka (kayıpsız, yerinde) vs Unix soket vs gRPC: dağıtım (K=4) ve 4 MB tek alıcı.
- Medya hattı serveslotd altında vs soket.
- wasmtime/Extism ile aynı filtre (arm64'te native ↔ Wasm farkı Linux x86'dan farklı olabilir).
- Docker Desktop macOS'ta sanal makine; yalnız başlatma/bellek kıyası, ayar farkı belgelenir.

**Bitti sayılır:** results/<tarih>-arm64-*.json; BENCHMARKS'a makine adıyla eklendi.

**Kapsam dışı:** Windows.
