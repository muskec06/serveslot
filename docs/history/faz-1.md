

### faz-1/07a-medya-hatti-olcum — tamam (d3f1e38)
- Ne var: crates/serveslot-bench/src/pipeline.rs (`pipeline`, `pipe-sink/filter/src` süreçleri); paths.rs `Producer::send_with`; tests/quick.rs hat testi; README tablosu
- Çalıştır: `target/release/serveslot-bench pipeline --out results/<tarih>-x86-medya-hatti.json` (~6 dk)
- Ölçüm (results/2026-12-04-x86-medya-hatti.json, Xeon 4 vCPU VM): CPU ms/çerçeve halka 13.7, soket 16.3, gRPC 24.7–26.6, yerinde 13.0; 30 fps p50 13.8/14.3/18.7–24.0 ms; en yüksek hız 84–88 vs 79 fps
- Karar: 07 bölündü; 07b (serveslotd altında) E-1/E-2'yi bekliyor. Ara rapor: docs/reports/2026-12-05-faz-1-ara.md
- Açık: en yüksek hızda halka gecikmesi (~185 ms) kuyruk derinliği (8 yuva); iş işlem ağırlıklı.
