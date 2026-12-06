# 02d — Windows: serveslotd ve gömülü kip

**Amaç:** `serveslotd` ve gömülü kip crate'i Windows'ta derlenir ve çalışır; Unix'e özgü kalan yerler (selfupdate, sinyaller, Unix soketli yönetim) arayüz arkasında veya açık "Windows'ta yok" hatasıyla.

**Önkoşul:** 02c.

**Oku:** docs/plans/windows-kirilma.md (envanter); crates/serveslotd/src/main.rs; crates/serveslot-core/src/selfupdate.rs; 02c devir notu.

**Yapılacaklar**
- serveslotd: Ctrl+C/kapanış olayıyla temiz kapanma; yönetim kanalı (Unix soket yerine adlandırılmış boru veya şimdilik kapalı, kararı yaz).
- selfupdate: Windows'ta açık Unsupported (06'da servisle).
- Gömülü kip ve testee tüm kipleri; smoke (çökme izolasyonu) ve embedded testleri Windows CI'da.
- devices testi: sahte cihazlar Windows'ta (pty yok: seri testleri cfg(unix)).

**Bitti sayılır:** Windows CI'da smoke ve embedded yeşil; Linux/macOS testleri değişmeden yeşil.

**Kapsam dışı:** Olayla uyandırma (03), sanal alan (04), sınırlar (05), Windows servisi (06).
