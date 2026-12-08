# 02 — Root olmadan yalıtım

**Amaç:** Kullanıcı kipinde (root yok, eklentiler aynı uid) kötü niyetli eklenti takımının sonucu ölçülür; tutmayan yerler ya kapatılır ya SECURITY.md'de açıkça yazılır.

**Önkoşul:** 01.

**Oku:** scripts/hostile_check.py, SECURITY.md, crates/serveslot-core/src/platform/linux/ (sandbox, child).

**Yapılacaklar**
- `hostile_check.py --user`: root'suz serveslotd ile aynı denemeler; beklenen sonuçlar kipe göre.
- Aynı uid'de ptrace/kill/`/proc` erişimi: Landlock ABI 6 sinyal kapsamı, `PR_SET_DUMPABLE`, kullanıcı ad alanı (unprivileged userns açıksa PID/mount ad alanı) ile kapatılabilenler kapatılır.
- Kullanıcının ev klasörüne (ör. `~/.ssh`) erişim reddedilir; testi var.
- CI işi (iki mimari).

**Bitti sayılır:** kullanıcı kipinde takım yeşil; kalan sınırlar SECURITY.md'de.

**Kapsam dışı:** Root kipinin değiştirilmesi (Faz 5'te kapandı).
