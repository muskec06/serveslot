# 04 — Python SDK: memoryview ile ödünç

**Amaç:** Python eklentisi kaydı kopyalamadan okur ve yazar (memoryview; numpy `frombuffer` uyumlu).

**Önkoşul:** 03.

**Oku:** sdk/python/serveslot_plugin.py.

**Yapılacaklar**
- `with topic.loan(n) as mv:` (çıkışta yayınlanır, istisnada yayınlanmaz); `with topic.borrow(timeout) as mv:` (çıkışta görünüm `release()` edilir, sonra erişim hata verir); `intact()` karşılığı.
- ARM'deki çitler (S5) ve bekleyen sayacı korunur; Python 3.9+.
- Saldırı takımı Python kurbanını ödünç yoluyla da koşar.

**Bitti sayılır:** Üç platformda testler yeşil; Python yerinde yol 01 hedefini tutar.

**Kapsam dışı:** Gömülü host.
