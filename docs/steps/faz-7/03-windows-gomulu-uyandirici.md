# 03 — Windows gömülü host uyandırıcısı

**Amaç:** Gömülü `Host` Windows'ta 5 ms yoklama yerine olayla uyanır.

**Önkoşul:** 02 (aynı arayüz).

**Oku:** crates/serveslot-core/src/platform/windows/child.rs, 02'nin devir notu.

**Yapılacaklar**
- Windows `Waker`: WaitForMultipleObjects (eklenti süreç tanıtıcıları + istek olayı, 64 sınırında gruplama); `next_wakeup` Windows'ta da gerçek zaman döner.
- idle_cost.py `--embedded` Windows'ta (bağlam geçişi yoksa CPU zamanı ölçütü); windows.yml'de adım.
- Hedef: boşta ≤ 2 uyanma/sn veya CPU ≤ %0,1; çökme sonrası yeniden başlatma testi yeşil.

**Bitti sayılır:** Windows CI'da ölçüm results/'ta; testler yeşil.

**Kapsam dışı:** Windows paketleri (ertelendi).
