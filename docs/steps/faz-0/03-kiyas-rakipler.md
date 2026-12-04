# 03 — Kıyas: rakip eklenti modelleri

**Amaç:** Aynı işi rakiplerin kullandığı yollarla ölçmek (02'nin düzeneğiyle).

**Oku:** 02'nin devir notu ve sonucu; docs/PROJECT.md "Rakipler ve konum".

**Yapılacaklar**
- gRPC (go-plugin'in yolu: süreç dışı eklenti, gRPC üzerinden; Rust'ta tonic veya eşdeğeri) — büyük kayıt aktarımı.
- WASM: aynı hesap işi (ör. çerçeve üzerinde basit filtre) native eklentide ve wasmtime/Extism'de: hesap süresi
  + host↔eklenti veri geçiş maliyeti.
- Docker/Podman: makinede varsa açılış ve bellek (Edgeslot'un docker_compare yöntemiyle); yoksa "ölçülmedi".
- Bağımlılık seçimleri DECISIONS'a; hepsi yalnızca hostslot-bench'te (D-005). Adil düzenek: ayarlar belgelenir.
- results/<tarih>-x86-rakip-kiyas.json.

**Bitti sayılır:** Her rakip için ölçüm ya da "ölçülmedi + neden"; sonuç repoda.

**Kapsam dışı:** Rakip sayılarını literatürden aktarmak.
