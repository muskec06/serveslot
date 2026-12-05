# 04 — macOS sanal alanı

**Amaç:** Eklentiye yalnızca manifestte bildirdiği erişim; Landlock/seccomp'un macOS karşılığı.

**Önkoşul:** 03a.

**Oku:** crates/serveslot-core/src/platform/ (linux/sandbox.rs, linux/sandbox_tables.rs), manifest.rs.

**Yapılacaklar**
- Seatbelt (`sandbox_init` / SBPL profili) manifestten üretilir: okuma/yazma yolları, ağ yok varsayılanı.
- Kaçış denemeleri testi (Linux'taki sandbox testlerinin karşılığı).
- Seatbelt'in belgelenmemiş olması risk olarak devir notuna; profil üretimi tek modülde.

**Bitti sayılır:** sandbox testinin macOS sürümü yeşil.

**Kapsam dışı:** Uygulama Sandbox'ı / imzalama (yayın kararı D-001).
