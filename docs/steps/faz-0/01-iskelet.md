# 01 — Repo iskeleti ve Edgeslot çekirdeğine bağlanma

**Amaç:** Derlenen, test edilen, check'i yeşil bir cargo workspace; çekirdek Edgeslot'tan (D-003).

**Oku:** docs/DECISIONS.md (D-003, D-005); Edgeslot'ta crates/edgeslotd/src/lib.rs (dışa açık API).

**Yapılacaklar**
- Workspace: `crates/hostslotd` (ikili), `crates/hostslot-bench` (kıyas; rakip bağımlılıkları yalnız burada).
- `hostslotd`: edgeslotd kitaplığını git bağımlılığıyla (sabit rev) kullanıp bir eklenti klasörünü çalıştırır;
  Edgeslot'un `run` davranışının sunucu tarafı ince sarmalayıcısı. Eksik/kapalı API varsa listesi devir notuna
  (Edgeslot'ta yapılacak değişiklik olarak; çatallanma yok).
- `scripts/check.sh` gerçek aşamalarla: fmt, clippy -D warnings, test, release build. README'ye kurulum/derleme.
- Bir duman testi: örnek iki eklentili zincir hostslotd altında çalışır, biri öldürülünce yalnız o yeniden başlar.

**Bitti sayılır:** check yeşil; duman testi geçiyor; Edgeslot rev'i Cargo.toml'da sabit.

**Kapsam dışı:** Kıyas ölçümü (02/03), systemd (04), gömülü kip (05).
