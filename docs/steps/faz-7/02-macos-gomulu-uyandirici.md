# 02 — macOS gömülü host uyandırıcısı

**Amaç:** Gömülü `Host` macOS'ta 5 ms yoklama yerine olayla uyanır (Linux'ta pidfd, D-072).

**Önkoşul:** Faz 6 kapısı.

**Oku:** crates/serveslot-core/src/platform/linux/child.rs (`Waker`), crates/serveslot-core/src/platform/macos/child.rs, crates/serveslot-core/src/supervisor.rs (`next_wakeup`), scripts/idle_cost.py (`--embedded`).

**Yapılacaklar**
- macOS `Waker`: kqueue (EVFILT_PROC NOTE_EXIT eklenti pid'leri + istek borusu EVFILT_READ); `next_wakeup` macOS'ta çalışan eklenti için "hemen" dönmez.
- idle_cost.py `--embedded` macOS'ta çalışır (uyanma sayısı `proc_pidinfo`/`ps` ile; yoksa CPU zamanı); macos.yml'de adım.
- Hedef: boşta ≤ 2 uyanma/sn (D-071 bütçesi), eklenti çökünce yeniden başlatma süresi değişmez; testi var.

**Bitti sayılır:** macOS CI'da ölçüm results/'ta; embedded testleri macOS'ta yeşil.

**Kapsam dışı:** serveslotd'nin macOS döngüsü (ayrı adım gerekirse).
