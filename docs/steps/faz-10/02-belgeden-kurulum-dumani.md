# 02 — Belgeden kurulum dumanı

**Amaç:** README "Quick start" ve docs/INSTALL.md'deki komutlar, taslak sürümün paketleriyle temiz kaplarda harfiyen çalışır (belge = test).

**Önkoşul:** 01.

**Oku:** docs/INSTALL.md, README.md (Quick start), .github/workflows/linux.yml (`package`, `package-check`), scripts/package_linux.sh.

**Yapılacaklar**
- `scripts/quickstart_smoke.py`: belgelerdeki `sh` bloklarından işaretli olanları (`<!-- smoke -->`) çıkarır, paket dizinini bağlayarak kapta sırayla koşar; her blok için çıkış kodu ve süre JSON'a.
- CI `package-check` matrisinde (Debian 12/13, Ubuntu 24.04, Fedora 42, AlmaLinux 10; x86_64 + aarch64) koşar: kurulum → örnek eklenti → `serveslotd check` → kaldırma.
- Belgede çalışmayan komut düzeltilir (belge veya paket).

**Bitti sayılır:** results/<tarih>-*-kurulum-dumani.json: 10/10 kap × işaretli blokların hepsi 0 ile biter.

**Kapsam dışı:** macOS/Windows paketleri (ertelendi).
