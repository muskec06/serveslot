# 07a — Gerçek iş yükü: medya hattı ölçümü (çekirdek halkası doğrudan)

**Amaç:** Kıyas sayılarını gerçek bir işte göstermek (Faz 1 kapısı).

**Oku:** Faz 0 raporu; crates/serveslot-bench/src/{paths,main}.rs.

**Yapılacaklar**
- `serveslot-bench pipeline`: 1080p RGB çerçeve (6 220 800 B) kaynak → filtre (native kazanç) → özet
  (histogram) → üç süreç; aynı hat Unix soket, gRPC (unary/akış), Edgeslot halkası (kopyalı/yerinde
  yazma) ve shm-inplace ile; çerçeve/s, CPU ms/çerçeve, uçtan uca gecikme; en yüksek hız ve 30 fps.
- Halka yolları çekirdeğin halkasını memfd ile doğrudan kullanır (manifest 64 KB sınırı: E-1); bu not sonuçta.

**Bitti sayılır:** Ölçüm results/'ta; README'de ölçülen fark (kaynak dosyasıyla).

**Kapsam dışı:** serveslotd manifestiyle aynı hat (07b, E-1/E-2 sonrası); GPU, donanım kodlayıcı.
