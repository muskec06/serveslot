# 03a — Kıyas: gRPC (go-plugin yolu)

**Amaç:** go-plugin'in kullandığı yolu (süreç dışı eklenti, Unix soket üzerinde gRPC) 02'nin düzeneğiyle ölçmek.

**Oku:** 02'nin devir notu; crates/hostslot-bench/src/paths.rs.

**Yapılacaklar**
- tonic + prost (yalnız hostslot-bench'te, D-005); protoc gerektirmeyen kod üretimi.
- İki yol: tekli çağrı (kayıt başına RPC, go-plugin'in olağan kullanımı) ve istemci akışı (en iyi durum).
- Eklenti süreci gRPC sunucusu, ana süreç istemci; Unix soket. Ayar farkları (mesaj boyu sınırı, HTTP/2 pencereleri) belgelenir.
- Aynı oturumda referans yollarla (unix-stream, Edgeslot halkası, shm-inplace) birlikte: results/<tarih>-x86-rakip-kiyas.json.

**Bitti sayılır:** gRPC iki yolda tüm boylarda ölçülmüş; sonuç repoda; tek komut.

**Kapsam dışı:** WASM (03b), Docker (03c).
