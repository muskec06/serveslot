

### faz-9/05-gomulu-host-odunc — tamam (b31d460, ae29f69)
- Ne var: ring.rs bölünmüş ödünç `Publisher::begin_loan/commit_loan/abort_loan`, `Subscriber::begin_borrow/end_borrow` (açık ödünç tipte tutulur; açıkken `send`/`loan` hata); ffi.rs + serveslot.h `serveslot_publish_begin/commit/abort`, `serveslot_recv_begin/end`; host `Loan`/`Borrowed` dışa açar; demo relay ödünçle okur/yazar (yırtık kare yayınlanmaz); EMBEDDING.md
- Sonraki adımın kullanacağı: kopyasız zincir uygulama→relay→uygulama (`application_and_plugin_move_big_records_by_loan` düzeni), C ABI begin/end
- Çalıştır: `cargo test -p serveslot --test embedded by_loan`
- Ölçüm: yok (doğruluk; 1 MiB kayıt, kayıpsız, Rust ve C ABI; yerel x86 + CI macOS/Windows testleri yeşil)
- Karar: D-107
- Açık/sorun: demo relay artık kopyasız: Faz 6/7 masaüstü ölçümleri bir sonraki koşuda değişebilir (06'da yeniden ölçülecek)
