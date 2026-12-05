# 01 — macOS deneme ortamı

**Amaç:** macOS'ta derleme ve test çalıştırılabilen bir makine; çekirdeğin bugün macOS'ta nerede kırıldığını görmek.

**Önkoşul:** Kullanıcı kararı: deneme makinesi (kullanıcının Mac'i Remote Control ile ya da ücretli macOS CI).

**Oku:** docs/plans/faz-2-taslak.md; crates/serveslot-core/src/lib.rs (modül listesi).

**Yapılacaklar**
- Araç zinciri (rustup stable, aarch64-apple-darwin), `cargo build --workspace` denemesi.
- Desteklenmeyen platformda derleme açık hata vermeli (CLAUDE.md): bugünkü durumu bir listeye dök (crate/modül → Linux'a özgü çağrı).
- `scripts/check.sh` macOS'ta ne kadar çalışıyor; sonuç results/<tarih>-arm64-macos-ortam.json.

**Bitti sayılır:** Makinede `cargo build` çalıştı; kırılan yerlerin listesi adım 02'nin girdisi olarak repoda.

**Kapsam dışı:** Kod taşıma.
