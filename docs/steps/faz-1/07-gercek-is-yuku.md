# 07 — Gerçek iş yükü örneği: medya hattı

**Amaç:** Kıyas sayılarını gerçek bir işte göstermek (Faz 1 kapısı).

**Oku:** Faz 0 raporu; serveslot-bench sonuçları.

**Yapılacaklar**
- Örnek hat: ham görüntü çerçeveleri (ör. 1080p RGB, ~6 MB) üretici → filtre (native) → kodlayıcı/özet → tüketici;
  aynı hat Unix soket ve gRPC ile; çerçeve/s, CPU, gecikme.
- Serveslot hattı kopyasız okuma (03) ile.

**Bitti sayılır:** Üç sürümün ölçümü repoda; README'de ölçülen fark (kaynak dosyasıyla).

**Kapsam dışı:** GPU, donanım kodlayıcı.
