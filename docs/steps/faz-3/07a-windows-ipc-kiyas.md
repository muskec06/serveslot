# 07a — Windows'ta IPC kıyası

**Amaç:** Faz 0 kıyası Windows'ta: kayıpsız halka (kopyasız) ve halka, Winsock AF_UNIX, TCP loopback, adlandırılmış boru ve gRPC'ye karşı; iki süreç arası büyük kayıt.

**Önkoşul:** 06c.

**Oku:** docs/BENCHMARKS.md (macOS bölümü); crates/serveslot-bench/src/sys.rs.

**Yapılacaklar**
- serveslot-bench Windows'ta derlenir (yol listesi platforma göre): `afunix-stream`, `tcp-loopback`, `named-pipe`, `ring-copy`, `ring`, `ring-lossless`, `grpc-unary`, `grpc-stream` (TCP loopback).
- Halkalar olayla uyanır (D-036); üretici, tüketicinin kill-on-close Job'unda.
- Rakip ayarları adil: tamponlar varsayılan ve 4 MiB (D-031); aynı CI işi içinde.

**Bitti sayılır:** results/<tarih>-x86-win-ipc*.json; BENCHMARKS'a makine adıyla.

**Kapsam dışı:** dağıtım (fan-out), medya hattı, Wasm, Docker, ACL temizliği (07b).
