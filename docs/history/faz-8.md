# Faz 8 — eski devir notları

### faz-8/01-tehdit-modeli — tamam (ece4685)
- Ne var: docs/THREAT_MODEL.md (varlıklar, 4 saldırgan, 12 güven sınırı B1–B12, her biri test adıyla ya da eksik → adım); SECURITY.md bağlantısı
- Sonraki adımın kullanacağı: B12 → 02 (RUSTSEC), B5/B6 → 03, B11 → 04, B1/B2 macOS/Windows → 05, B7–B10 → 06
- Çalıştır: yok (belge)
- Ölçüm: yok
- Karar: yok (sınır listesi kapı adımında gate_faz8.py ölçütlerine bağlanır)
- Açık/sorun: paket yolunda sürüm düşürme koruması bulunamadı (B7/B8, 06'ya yazıldı); B10 slots klasörü yalnız izinle korunuyor

### faz-8/02-bagimlilik-aciklari — tamam (2eebc19)
- Ne var: scripts/rustsec_audit.py (cargo audit --json sarmalayıcı; açık ve yanked → FAIL, ürün/bench ayrımı), scripts/rustsec_ignore.txt (boş, gerekçe zorunlu), .github/workflows/audit.yml (her push + haftalık)
- Sonraki adımın kullanacağı: rustsec.json artifact'ı (gate_faz8.py)
- Çalıştır: `python3 scripts/rustsec_audit.py` (cargo-audit 0.23.0 gerekir)
- Ölçüm: ilk tarama 20 bulgu: 17 açık yalnız bench'te (wasmtime 49.0.7 ×14, serde_json 1.0.154 ×3), ürünün kullandığı serde 1.0.229 yanked; düzeltme sonrası 0 (results/2026-12-10-x86-rustsec.json)
- Karar: D-084
- Açık/sorun: yok

### faz-8/03a-paylasimli-bellek-saldirilari — tamam (ba0579b)
- Ne var: testee `ringattack` kipi (7 saldırı), sdk `Client::open_raw` (gizli, unix), sdks.rs `hostile_plugin_on_shared_memory` (C/Py/Rust kurbanlar, yeniden başlatma 0 şartı)
- Sonraki adımın kullanacağı: `SERVESLOT_ATTACK_ONLY=<kip>` tek saldırı, `SERVESLOT_ATTACK_OUT` JSON satırları
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 durum, 0 çökme; takılma: lossy zero-waiters'ta Rust abonesi; lossless freeze/cursors-low/zero-waiters'ta tüm okuyucular (results/2026-12-10-x86-paylasimli-bellek-saldirilari.json, x86 Xeon 2,3 GHz konteyner)
- Karar: D-085 (03 bölündü: 03b düzeltme, 03c fuzz)
- Açık/sorun: önceki bir turda Py lossless spam-words'te 24 kayıp gördü, tekrarlanmadı (03b'de izlenecek)

### faz-8/03b-paylasimli-bellek-duzeltmeler — tamam (0af6637)
- Ne var: ring.rs `Subscriber::wait_for` uyarlanır dilim (SLICE_MIN 5 ms/SLICE_MAX 4 s), C `ssp_recv` aynısı (`slice_ns`); supervisor.rs `restart_stalled_readers` + `Config::lossless_stall` (10 s); bus.rs `Topic::blocking_readers` (sahipsiz yuvaları temizler)
- Sonraki adımın kullanacağı: saldırı testi beklenti düzeyleri (2/1/0); 03d cursors-* durumlarını 2'ye çıkarır
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 durumda çökme 0; takılma yalnız garbage-ring (beklenen) ve cursors-low (bilinen sınır) (results/2026-12-10-x86-paylasimli-bellek-duzeltmeler.json, x86 Xeon 2,3 GHz konteyner)
- Karar: D-086; 03d adımı eklendi; ara rapor docs/reports/2026-12-10-faz-8-ara.md
- Açık/sorun: imleç sahteleme lossless'ta kayıp yaptırabilir (03d); boşta uyanma CI idle_cost'ta doğrulanacak
