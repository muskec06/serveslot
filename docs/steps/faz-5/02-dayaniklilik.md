# 02 — Dayanıklılık koşusu (sızıntı ve uzun süre)

**Amaç:** serveslotd saatlerce yük ve çökme altında: bellek, fd, iş parçacığı, cgroup ve paylaşımlı bellek sayıları sabit kalır.

**Önkoşul:** 01.

**Oku:** scripts/load_test.py, results/*-uzun-kosu*.json (faz-0/04b).

**Yapılacaklar**
- `scripts/soak.py`: N eklenti, veri akışı, rastgele çökme/öldürme, eklenti kur/kaldır döngüsü; her dakika serveslotd RSS, fd, thread, /dev/shm ve cgroup sayısı.
- CI'da 2 saatlik koşu (elle tetiklenir); yerelde kısa sürüm testte.
- Eğilim ölçütü: ilk 10 dakikadan sonra RSS artışı < %5, fd/thread/shm sabit.

**Bitti sayılır:** 2 saatlik koşu ölçütü geçer; results/<tarih>-x86-dayaniklilik.json.

**Kapsam dışı:** Çok makineli dağıtık yük.
