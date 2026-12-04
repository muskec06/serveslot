# 02 — Kıyas düzeneği: kopyasız yol vs standart IPC

**Amaç:** Hostslot'un varlık sebebini ilk kez ölçmek: büyük kayıtta kopyasız paylaşımlı bellek yolu,
aynı makinede standart IPC'ye göre ne kadar hızlı ve ne kadar az CPU harcıyor? (D-004)

**Oku:** CLAUDE.md "Ana kural"; Edgeslot'ta crates/edgeslot-bench (mevcut veri yolu ölçümü), crates/edgeslotd/src/bus.rs.

**Yapılacaklar**
- `hostslot-bench`: üretici → tüketici, kayıt boyu 4 KB, 64 KB, 1 MB, 4 MB; sabit hız ve azami hız kipleri.
- Yollar (yalnızca std): Hostslot/Edgeslot veri yolu (kopyasız), Unix soket (stream ve seqpacket), pipe,
  aynı memfd'ye kopyalayarak yazma (kopyanın kendi maliyeti).
- Ölçüm: aktarım (MB/s, kayıt/s), gecikme p50/p99, iki tarafın CPU süresi (getrusage), bellek; her nokta
  birden çok tekrar, medyan + dağılım. Makine bilgisi JSON'a.
- results/<tarih>-x86-ipc-kiyas.json; kısa yorum devir notuna.

**Bitti sayılır:** Ölçüm tekrarlanabilir tek komutla; sonuç repoda; kopyasız yolun üstün olmadığı noktalar da yazılı.

**Kapsam dışı:** gRPC/WASM/Docker (03).
