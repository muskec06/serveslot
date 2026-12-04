# Kararlar

Biçim: `D-NNN | tarih | adım | karar | gerekçe (kısa)`. Değişen karar silinmez; "→ D-MMM ile değişti" eklenir.

| No | Tarih | Adım | Karar | Gerekçe |
| --- | --- | --- | --- | --- |
| D-001 | 2026-12-04 | kuruluş | Hostslot, Edgeslot'tan ayrı repo; lisans ücretli katman/ürün kararıyla verilir (o zamana kadar LICENSE yok, yayın yok) | Kullanıcı kararı (Edgeslot D-063) |
| D-002 | 2026-12-04 | kuruluş | Ad: Hostslot | crates.io/PyPI/npm'de boş, web'de aynı adlı ürün yok; Edgeslot ile aile adı; marka araması kullanıcıda → D-009 ile değişti |
| D-003 | 2026-12-04 | kuruluş | Çekirdek (edgeslotd lib, edgeslot-proto, edgeslot-sdk) Edgeslot'tan git bağımlılığıyla, sabit rev; çekirdek değişikliği önce Edgeslot'ta | Çatallanma ve kayma olmaz; Edgeslot bakımda, ortak çekirdek orada |
| D-004 | 2026-12-04 | kuruluş | Faz 0 yalnızca Linux x86_64; ilk iş kıyas ölçümü; üstünlük ölçülmezse kapıda yön değiştirilir | Sunucuda bellek avantajı değersiz; varlık sebebi kopyasız veri + native hız |
| D-005 | 2026-12-04 | kuruluş | Rakip kütüphaneleri (gRPC, wasmtime/Extism) yalnızca kıyas crate'ine; ürün bağımlılığı olmaz | Çekirdek hafif kalır |
| D-006 | 2026-12-04 | faz-0/01 | Edgeslot git bağımlılığı git CLI ile çekilir (`.cargo/config.toml` net.git-fetch-with-cli); duman testi eklentileri hostslotd paketinde `hostslot-demo-*` ikilileri | Özel repo kimliği git'ten gelir; test `CARGO_BIN_EXE_*` ile ikiliyi bulur |
| D-007 | 2026-12-04 | faz-0/02 | IPC kıyasında halka yolları SDK'yı `from_fds` ile doğrudan kullanır (manifest 64 KB sınırı atlanır), kayıpsızlık için kıyas tarafında kredi akış kontrolü eklenir; her ölçüm ayrı tüketici+üretici süreç çifti, 1 ısınma + 5 tekrar, medyan | Soketler kayıpsız; adil kıyas için halka da kayıpsız olmalı; 1M/4M bugün çalışma zamanında yok |
| D-008 | 2026-12-04 | faz-0/03a | gRPC rakibi: tonic 0.14 + prost, protoc'suz `tonic_build::manual` kod üretimi; eklenti = gRPC sunucusu, Unix socketpair; azami mesaj 64 MiB, HTTP/2 adaptif pencere (grpc-go BDP'ye denk); tekli ve istemci akışı ayrı yol | go-plugin'in yolu; protoc bağımlılığı yok; ayarlar rakibe karşı adil |
| D-009 | 2026-12-04 | faz-0/03b | "Hostslot" çalışma adı olarak kalır; yeni ad Faz 0 kapısında (devam kararıyla) seçilir; adaylar Serveslot, Rackslot (crates.io/PyPI/npm/GitHub'da boş, 2026-12-04) | GitHub'da aynı adlı etkin proje (ryusenkei-inc/hostslot, Go, ajan kaynak zamanlayıcı, 2026-11) ve hostslot.com (web barındırma) var; yayın yok, ad değişimi kapıya kadar ucuz |
| D-010 | 2026-12-04 | faz-0/03b | WASM rakibi: wasmtime 49 (Extism 1.41 ile aynı ana sürüm, tek derleme) + Extism, WASI'siz; konuklar Rust → wasm32 simd128, ayrı cargo projesi (workspace dışı, betikle derlenir); native iki kez: x86-64 temel ve target-cpu=native; test yalnız el yazımı WAT ile tesisatı sınar | Aynı kaynak (filter_fn.rs) iki tarafta; check.sh wasm32 hedefi istemez |
| D-011 | 2026-12-04 | faz-0/04a | systemd: sd_notify/watchdog ve journald std ile (UnixDatagram); eklenti çıktısı çekirdeğin plugin.log dosyalarını izleyerek journald'a eklenti adıyla aktarılır; varsayılan durum klasörü /var/lib/hostslot/state | Çekirdekte günlük kancası yok; çekirdek değişikliği (log sink) Edgeslot'a sonra önerilir |
| D-012 | 2026-12-04 | faz-0/05 | Gömülü kip: Edgeslot Supervisor uygulamanın arka plan iş parçacığında; uygulama eklentilerin abone olduğu (yayıncısı olmayan) konulara tek yayıncı olarak yazar; varsayılan RunAs::Same; C ABI opak tutamaçlarla taslak (unsafe yalnız ffi.rs) | Çekirdek değişikliği gerekmeden kopyasız kanal; tek yazar kuralı korunur |
