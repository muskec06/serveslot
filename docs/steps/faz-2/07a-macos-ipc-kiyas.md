# 07a — macOS'ta IPC kıyası

**Amaç:** Faz 0/1 IPC kıyaslarını Apple Silicon'da yinelemek; iddia ölçümle (07'nin ilk yarısı).

**Önkoşul:** 06b.

**Oku:** docs/BENCHMARKS.md; scripts/bench_ipc.sh, bench_rakip.sh.

**Yapılacaklar**
- serveslot-bench macOS'ta derlenir (memfd → POSIX shm, futex → ulock, SEQPACKET yolu atlanır).
- Halka (kayıpsız, yerinde) vs Unix soket vs boru vs gRPC: tek alıcı, tüm boyutlar (4 MB dahil).
- Dağıtım (1 üretici, K=1,2,4 tüketici).

**Bitti sayılır:** results/<tarih>-arm64-*.json; BENCHMARKS'a makine adıyla eklendi.

**Kapsam dışı:** Medya hattı, Wasm, Docker (07b); Windows.
