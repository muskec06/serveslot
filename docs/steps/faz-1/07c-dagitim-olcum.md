# 07c — Dağıtım (fan-out) ölçümü

**Amaç:** Serveslot'un en güçlü olduğu işi ölçmek: bir üretici, çok tüketici; her tüketici her kaydı alır.

**Yapılacaklar**
- `serveslot-bench fanout`: 1 MB kayıt, K = 1, 2, 4 tüketici süreci; Unix soket (K kez yazma), gRPC akışı
  (K akış), Edgeslot halkası (tek yazma, K abone kopyalayarak okur), shm-inplace (K abone yerinde okur);
  kayıpsız (halkada en yavaş tüketiciye göre kredi). Teslim edilen MB/s, CPU s/GB, üretici CPU'su.

**Bitti sayılır:** Ölçüm results/'ta, README ve docs/BENCHMARKS.md'de.

**Kapsam dışı:** serveslotd manifestiyle (E-1 sonrası, 07b ile birlikte).
