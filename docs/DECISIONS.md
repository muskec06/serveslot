# Kararlar

Biçim: `D-NNN | tarih | adım | karar | gerekçe (kısa)`. Değişen karar silinmez; "→ D-MMM ile değişti" eklenir.

| No | Tarih | Adım | Karar | Gerekçe |
| --- | --- | --- | --- | --- |
| D-001 | 2026-12-04 | kuruluş | Hostslot, Edgeslot'tan ayrı repo; lisans ücretli katman/ürün kararıyla verilir (o zamana kadar LICENSE yok, yayın yok) | Kullanıcı kararı (Edgeslot D-063) |
| D-002 | 2026-12-04 | kuruluş | Ad: Hostslot | crates.io/PyPI/npm'de boş, web'de aynı adlı ürün yok; Edgeslot ile aile adı; marka araması kullanıcıda |
| D-003 | 2026-12-04 | kuruluş | Çekirdek (edgeslotd lib, edgeslot-proto, edgeslot-sdk) Edgeslot'tan git bağımlılığıyla, sabit rev; çekirdek değişikliği önce Edgeslot'ta | Çatallanma ve kayma olmaz; Edgeslot bakımda, ortak çekirdek orada |
| D-004 | 2026-12-04 | kuruluş | Faz 0 yalnızca Linux x86_64; ilk iş kıyas ölçümü; üstünlük ölçülmezse kapıda yön değiştirilir | Sunucuda bellek avantajı değersiz; varlık sebebi kopyasız veri + native hız |
| D-005 | 2026-12-04 | kuruluş | Rakip kütüphaneleri (gRPC, wasmtime/Extism) yalnızca kıyas crate'ine; ürün bağımlılığı olmaz | Çekirdek hafif kalır |
| D-006 | 2026-12-04 | faz-0/01 | Edgeslot git bağımlılığı git CLI ile çekilir (`.cargo/config.toml` net.git-fetch-with-cli); duman testi eklentileri hostslotd paketinde `hostslot-demo-*` ikilileri | Özel repo kimliği git'ten gelir; test `CARGO_BIN_EXE_*` ile ikiliyi bulur |
