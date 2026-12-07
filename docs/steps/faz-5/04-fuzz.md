# 04 — Bulanık sınama (fuzzing): ayrıştırıcılar

**Amaç:** Dışarıdan gelen her girdi (slot.toml, .slot paketi, imza/özet dosyaları, denetim protokolü iletileri) bozuk veride panik/asılma/aşırı bellek olmadan reddedilir.

**Önkoşul:** —

**Oku:** crates/serveslot-core/src/{manifest,package,sign}.rs, crates/serveslot-proto/src/.

**Yapılacaklar**
- `fuzz/` (cargo-fuzz, nightly; çekirdeğe bağımlılık eklemez) hedefleri; CI'da elle tetiklenen iş, hedef başına süre sınırı.
- Kararlı Rust'ta std ile çalışan kısa rastgele girdi testleri (her `cargo test`'te).
- Bulunan her hata için düzeltme + gerileme testi.

**Bitti sayılır:** hedef başına ≥ 30 dk fuzz bulgusuz; bulgular ve düzeltmeler results/'ta.

**Kapsam dışı:** Eklentinin kendi kodunun fuzz'lanması.
