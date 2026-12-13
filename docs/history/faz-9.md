## Faz 9

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-olcum-tabani](steps/faz-9/01-olcum-tabani.md) | tamam | (76ca313, 156eff7) |
| [02-rust-odunc-api](steps/faz-9/02-rust-odunc-api.md) | tamam | (c706f40, f53d7a9) |
| [02b-intel-1mb-yerinde](steps/faz-9/02b-intel-1mb-yerinde.md) | tamam | (6180ac0, e78119e) |
| [03-c-odunc-api](steps/faz-9/03-c-odunc-api.md) | tamam | (f1f66d3, a4ca004, a04c17e) |
| [04-python-odunc-api](steps/faz-9/04-python-odunc-api.md) | tamam | (428a3da, 6c9ff63) |
| [05-gomulu-host-odunc](steps/faz-9/05-gomulu-host-odunc.md) | tamam | (b31d460, ae29f69) |
| [06a-kopyasiz-zincir](steps/faz-9/06a-kopyasiz-zincir.md) | tamam | (9e17b4d, 0a94329) |
| [06b-buyuk-kayit-kiyas](steps/faz-9/06b-buyuk-kayit-kiyas.md) | tamam | (4b00773, e642418) |
| [07-faz9-kapisi](steps/faz-9/07-faz9-kapisi.md) | tamam (kapı 4/5) | (19c549b, 1b80219) |

Kapı: 4/5, istisna kullanıcıca kabul (D-111, D-112), 2026-12-13.



### faz-9/05-gomulu-host-odunc — tamam (b31d460, ae29f69)
- Ne var: ring.rs bölünmüş ödünç `Publisher::begin_loan/commit_loan/abort_loan`, `Subscriber::begin_borrow/end_borrow` (açık ödünç tipte tutulur; açıkken `send`/`loan` hata); ffi.rs + serveslot.h `serveslot_publish_begin/commit/abort`, `serveslot_recv_begin/end`; host `Loan`/`Borrowed` dışa açar; demo relay ödünçle okur/yazar (yırtık kare yayınlanmaz); EMBEDDING.md
- Sonraki adımın kullanacağı: kopyasız zincir uygulama→relay→uygulama (`application_and_plugin_move_big_records_by_loan` düzeni), C ABI begin/end
- Çalıştır: `cargo test -p serveslot --test embedded by_loan`
- Ölçüm: yok (doğruluk; 1 MiB kayıt, kayıpsız, Rust ve C ABI; yerel x86 + CI macOS/Windows testleri yeşil)
- Karar: D-107
- Açık/sorun: demo relay artık kopyasız: Faz 6/7 masaüstü ölçümleri bir sonraki koşuda değişebilir (06'da yeniden ölçülecek)
