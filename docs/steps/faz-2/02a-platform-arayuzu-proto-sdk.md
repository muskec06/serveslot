# 02a — Platform arayüzü: proto ve SDK

**Amaç:** Kontrol soketi, paylaşımlı bellek ve bekle/uyandır tek arayüzün (`serveslot_proto::platform`) arkasında; Linux davranışı aynı.

**Önkoşul:** 01 (docs/plans/macos-kirilma.md).

**Oku:** crates/serveslot-proto/src/wire.rs; crates/serveslot-sdk/src/ring.rs; crates/serveslot-core/src/bus.rs (`sealed_memfd`).

**Yapılacaklar**
- `platform::{control_pair, SEND_FLAGS, RECV_FLAGS, shared_memory, wait, wake_all}`; Linux uygulaması mevcut kod.
- Desteklenmeyen platformda `compile_error!` (her crate proto'ya bağlı: tek, açık hata).
- Linux A/B: eski ve yeni ikili aynı makinede dönüşümlü (fanout K=4, 4 MB kayıpsız, medya hattı CPU).

**Bitti sayılır:** check.sh yeşil; A/B'de %5'ten fazla kötüleşme yok (results/); macOS'ta tek açık hata.

**Kapsam dışı:** Çekirdeğin sanal alanı, süpervizörü, sınırları (02b); macOS uygulamaları (03–05).
