# 08a — Faz 4 kapısı: paketten kurulan ürün (Linux)

**Önkoşul:** 01–03, 06–07 (04–05 ertelendi, D-055).

**Oku:** scripts/gate_faz3.py (biçim), .github/workflows/release.yml, docs/INSTALL.md.

**Yapılacaklar**
- `scripts/gate_faz4.py`: taslak Release paketleri systemd'li temiz koşucuda (x86_64, aarch64) kurulur; özet/imza; C, Python, Rust eklentileri paketli serveslotd altında; servis (notify, durum, journal); çökme izolasyonu; imzalı kurulum, geri alma, güvenilmeyen imzanın reddi; purge iz bırakmaz; lisans denetimi; belgeler (INSTALL.md, temiz klon).
- release.yml `gate` işi (taslaktan sonra; `gate_only` ile yalnız kapı).

**Bitti sayılır:** iki mimaride kapı geçti; results/<tarih>-{x86,arm64}-gate-faz4.json.

**Kapsam dışı:** Faz 0–3 kapılarının yeniden koşusu ve faz raporu (08b).
