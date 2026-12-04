# 05 — SDK'lar: C ve Python eklenti tarafı, C ABI kesinleşmesi

**Amaç:** Dil bağımsızlığını kanıtlamak (CLAUDE.md: eklenti = her çalıştırılabilir dosya).

**Oku:** crates/serveslot/src/ffi.rs, include/serveslot.h; Edgeslot sdk/ klasörü (varsa mevcut SDK'lar).

**Yapılacaklar**
- Eklenti tarafı: C ve Python ile yayın/abone örnekleri (Edgeslot protokolüyle); testleri.
- Gömülü C ABI: hata metni, olay ayrıntısı, sürüm işlevi; C'den uçtan uca test (cc varsa).

**Bitti sayılır:** C ve Python eklentisi serveslotd altında Rust eklentisiyle konuşuyor; testler yeşil.

**Kapsam dışı:** Go/Java SDK.
