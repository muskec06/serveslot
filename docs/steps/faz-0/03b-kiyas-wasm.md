# 03b — Kıyas: WASM (wasmtime / Extism)

**Amaç:** Aynı hesap işi (ör. çerçeve üzerinde basit filtre) native eklentide ve wasmtime/Extism'de:
hesap süresi + host↔eklenti veri geçiş maliyeti.

**Oku:** 03a'nın devir notu; crates/hostslot-bench/src/paths.rs.

**Yapılacaklar**
- Bağımlılık seçimi DECISIONS'a; yalnız hostslot-bench'te (D-005). Ayarlar belgelenir.
- Kayıt boyları 02 ile aynı; native süreç dışı (Edgeslot halkası) ile kıyas.
- Sonuç results/<tarih>-x86-rakip-kiyas.json'a (ayrı dosya olabilir: ...-wasm).

**Bitti sayılır:** Ölçüm ya da "ölçülmedi + neden"; sonuç repoda; tek komut.

**Kapsam dışı:** gRPC (03a), Docker (03c).
