# 05b — macOS/Windows saldırgan eklenti takımı

**Amaç:** Linux'taki saldırgan eklenti takımının (scripts/hostile_check.py) karşılığı Seatbelt (macOS) ve AppContainer (Windows) altında.

**Önkoşul:** 05a.

**Oku:** scripts/hostile_check.py, crates/serveslot-core/src/platform/{macos,windows}/, SECURITY.md.

**Yapılacaklar**
- Platforma uyan saldırılar: bildirilmemiş dosya okuma/yazma, ağ, başka sürece sinyal/okuma, kontrol kanalı taklidi, süreç sayısı/bellek sınırı.
- macos.yml ve windows.yml'de adım; sonuç results/'ta.
- Reddedilemeyen saldırı varsa SECURITY.md'ye sınır olarak yazılır veya düzeltilir.

**Bitti sayılır:** İki platformda takım yeşil (ya da her istisna SECURITY.md'de gerekçeli).

**Kapsam dışı:** Yeni sandbox mekanizması.
