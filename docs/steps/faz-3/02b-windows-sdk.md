# 02b — Windows: Rust SDK

**Amaç:** serveslot-sdk Windows'ta derlenir ve çalışır: bölüm eşleme (`MapViewOfFile`), handle'lı kontrol kanalı, halka; Linux/macOS davranışı aynı.

**Önkoşul:** 02a.

**Oku:** crates/serveslot-sdk/src/{client.rs, map.rs, ring.rs, sys.rs, devices.rs}; crates/serveslot-proto/src/os.rs.

**Yapılacaklar**
- `std::os::fd` yerine `serveslot_proto::os`; map.rs Windows eşlemesi (salt-okur görünüm aboneye).
- devices: seri port Windows'ta (02c ile birlikte), gpio/i2c `Unsupported`.
- Linux A/B: fanout K=4 ve medya hattı CPU, eski/yeni ikili dönüşümlü, %5 sınırı.

**Bitti sayılır:** serveslot-sdk testleri Windows CI'da yeşil; A/B results/'ta.

**Kapsam dışı:** Çekirdek (02c), olayla uyandırma (03).
